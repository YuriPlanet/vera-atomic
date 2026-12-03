// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

mod air;
mod combat;
mod contact;
mod hash;
mod motion;
mod motion_commit;
mod occupancy;
mod orders;
mod relocation;
pub(super) mod straight;
mod yielding;

use super::path_queue::PathQueue;
use super::search::{SEARCH_LIMIT, SearchFailure, SearchProfile, SearchWorkspace};
use super::storage::{BitSet, DenseSparseSet};
use super::*;
use occupancy::{MotionReservations, Occupancy};
use std::collections::VecDeque;

pub const PATHS_PER_FRAME: usize = 32;
const RETRY_LIMIT: u8 = 8;

pub(crate) fn is_ground_mode(mode: Option<engine_schema::LocomotorMode>) -> bool {
    matches!(
        mode,
        Some(
            engine_schema::LocomotorMode::GroundTrack
                | engine_schema::LocomotorMode::GroundWheel
                | engine_schema::LocomotorMode::Infantry
                | engine_schema::LocomotorMode::Teleport
        )
    )
}

pub(super) fn terrain_allows(
    locomotor: Option<&engine_schema::LocomotorDef>,
    terrain: engine_map::TerrainCell,
) -> bool {
    locomotor.map_or_else(
        || terrain.allows_surface(1),
        |locomotor| {
            terrain.allows_surface(locomotor.surfaces.0)
                && locomotor.speed_by_land[usize::from(terrain.land_type)] > 0
        },
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MovementWork {
    pub requests: usize,
    pub search_pops: usize,
    pub pending: usize,
    pub candidate_checks: usize,
    pub orders_accepted: usize,
    pub requests_out_of_order: bool,
    pub yield_requests: usize,
    pub yield_candidate_checks: usize,
    pub yield_modifier_checks: usize,
    pub yield_modifier_budget_exhausted: bool,
    pub yields_awarded: usize,
    pub contact_checks: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovementStatus {
    pub ready: bool,
    pub arrivals: u64,
    pub cycles: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementDiagnosticKind {
    Rejected,
    NoPath,
    SearchBudget,
    FormationBudget,
    FormationFull,
    Congested,
    CombatBudget,
    AirBoundary,
    AirProfile,
    ContactBudget,
}
impl MovementDiagnosticKind {
    pub fn is_order_rejection(self) -> bool {
        matches!(
            self,
            Self::Rejected | Self::FormationBudget | Self::FormationFull
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovementDiagnostic {
    pub frame: u64,
    pub entity: Option<EntityId>,
    pub kind: MovementDiagnosticKind,
}
#[derive(Clone)]
struct Order {
    points: Vec<CellCoord>,
    kind: OrderKind,
    index: usize,
}
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum OrderKind {
    Move = 0,
    Patrol = 1,
    YieldPending = 2,
    Yielding = 3,
    AttackMove = 4,
    Guard = 5,
    Stopping = 6,
    ForceHold = 7,
}
#[derive(Default)]
struct Anchor {
    cell: Option<CellCoord>,
    facing: u16,
}
#[derive(Clone, Default)]
struct Unit {
    path: VecDeque<CellCoord>,
    straight: bool,
    orders: VecDeque<Order>,
    request: Option<(u64, SlotHandle)>,
    retries: u8,
    replans: u8,
    reserved: Option<CellCoord>,
    retreat: bool,
    surface_paused: bool,
    arrivals: u64,
    cycles: u64,
    combat_target: Option<SlotHandle>,
    chase_destination: Option<CellCoord>,
    chase_candidate_target: Option<(CellCoord, bool)>,
    chase_attempt: u8,
    combat_paused: bool,
    force_movement: bool,
    guard_retry_at: Option<u64>,
    last_contact: Option<(SlotHandle, CellCoord)>,
}
#[derive(Default)]
pub(super) struct Movement {
    anchors: Vec<Option<Anchor>>,
    units: DenseSparseSet<Unit>,
    occupancy: Occupancy,
    active: BitSet,
    combat: BitSet,
    combat_cursor: Option<u32>,
    combat_slots: Vec<u32>,
    moved_this_frame: BitSet,
    requests: PathQueue,
    search: SearchWorkspace,
    picked: Vec<u32>,
    pick_stamp: u32,
    work: MovementWork,
    diagnostics: Vec<MovementDiagnostic>,
    reservations: MotionReservations,
    deltas: Vec<MotionDelta>,
    contact_work_remaining: usize,
    contact_seen: Vec<Option<(u64, u32)>>,
}

#[derive(Clone, Copy)]
struct MotionDelta {
    entity: SlotHandle,
    action: MotionAction,
}

#[derive(Clone, Copy)]
enum MotionAction {
    Ready,
    Turn(u16),
    BeginRetreat,
    Retreat {
        position: Position,
        arrived: bool,
    },
    CancelPendingYield,
    Blocked(Option<YieldRequest>),
    StraightBlocked,
    Contact {
        target: SlotHandle,
        cell: CellCoord,
    },
    ContactDeferred,
    Teleport {
        cell: CellCoord,
    },
    ReleaseInvalidReservation {
        from: CellCoord,
        reserved: CellCoord,
        actual: CellCoord,
    },
    ResumeSurface,
    Straight {
        from: CellCoord,
        to: CellCoord,
        position: Position,
        facing: u16,
        arrived: bool,
        crossed: [Option<CellCoord>; 2],
    },
    Travel {
        from: CellCoord,
        to: CellCoord,
        position: Position,
        facing: u16,
        reserve: bool,
        arrived: bool,
    },
}

#[derive(Clone, Copy)]
struct YieldRequest {
    from: CellCoord,
    to: CellCoord,
    next: Option<CellCoord>,
}

fn ground_spawn_cell_at_center(position: Position) -> Option<CellCoord> {
    let x = position.x.to_bits();
    let y = position.y.to_bits();
    if (x & 0xffff_ffff) != 0x8000_0000 || (y & 0xffff_ffff) != 0x8000_0000 {
        return None;
    }
    Some(position.cell_floor())
}
impl Movement {
    pub(super) fn register_entity_slot(&mut self, slot: u32) {
        self.moved_this_frame.set(slot as usize, false);
    }

    pub(super) fn new(map: Option<&StaticMap>) -> Self {
        Self {
            occupancy: Occupancy::new(map.and_then(StaticMap::bounds)),
            ..Self::default()
        }
    }
    pub(super) fn can_spawn(&self, map: Option<&StaticMap>, position: Position) -> bool {
        let Some(map) = map else {
            return true;
        };
        ground_spawn_cell_at_center(position)
            .is_some_and(|cell| map.cell(cell).is_some_and(|c| !c.blocked) && !self.occupied(cell))
    }
    pub(super) fn cell_available(&self, map: Option<&StaticMap>, cell: CellCoord) -> bool {
        map.is_some_and(|map| map.cell(cell).is_some_and(|c| !c.blocked)) && !self.occupied(cell)
    }
    pub(super) fn cell_available_to(
        &self,
        map: Option<&StaticMap>,
        cell: CellCoord,
        entity: SlotHandle,
    ) -> bool {
        map.is_some_and(|map| map.cell(cell).is_some_and(|c| !c.blocked))
            && self
                .occupancy
                .owner(cell)
                .is_none_or(|owner| owner == entity)
    }
    pub(super) fn occupy_extra(&mut self, entity: SlotHandle, cell: CellCoord) {
        self.occupancy.insert(cell, entity);
        self.occupancy.mark_footprint(cell, entity);
    }
    pub(super) fn mark_footprint_anchor(&mut self, entity: SlotHandle, cell: CellCoord) {
        self.occupancy.mark_footprint(cell, entity);
    }
    pub(super) fn release_extra(&mut self, entity: SlotHandle, cell: CellCoord) {
        self.occupancy.remove(cell, entity);
    }
    pub(super) fn has_anchor(&self, entity: SlotHandle) -> bool {
        self.anchors
            .get(entity.slot as usize)
            .is_some_and(Option::is_some)
    }
    pub(super) fn in_transit(&self, entity: SlotHandle) -> bool {
        self.units
            .get(entity.slot)
            .is_some_and(|unit| unit.reserved.is_some())
    }
    fn occupied(&self, cell: CellCoord) -> bool {
        self.occupancy.owner(cell).is_some()
    }
    pub(super) fn occupant(&self, cell: CellCoord) -> Option<SlotHandle> {
        self.occupancy.owner(cell)
    }
    pub(super) fn has_footprints(&self) -> bool {
        self.occupancy.has_footprints()
    }
    pub(super) fn visit_footprints(
        &self,
        first: CellCoord,
        last: CellCoord,
        budget: &mut usize,
        visit: impl FnMut(CellCoord, SlotHandle) -> Result<(), ()>,
    ) -> Result<(), ()> {
        self.occupancy.visit_footprints(first, last, budget, visit)
    }
    pub(super) fn spawn(&mut self, entity: SlotHandle, position: Position) {
        let i = entity.slot as usize;
        if self.anchors.len() <= i {
            self.anchors.resize_with(i + 1, || None);
        }
        let cell = ground_spawn_cell_at_center(position);
        self.anchors[i] = Some(Anchor {
            cell,
            ..Anchor::default()
        });
        if let Some(cell) = cell {
            self.occupancy.insert(cell, entity);
        }
    }
    pub(super) fn despawn(&mut self, entity: SlotHandle) {
        if let Some(anchor) = self
            .anchors
            .get_mut(entity.slot as usize)
            .and_then(Option::take)
            && let Some(cell) = anchor.cell
        {
            self.occupancy.remove(cell, entity);
        }
        if let Some(unit) = self.units.remove(entity.slot) {
            if let Some(cell) = unit.reserved {
                self.occupancy.remove(cell, entity);
            }
            if let Some(request) = unit.request {
                self.requests.remove(&request);
            }
        }
        self.active.set(entity.slot as usize, false);
        self.combat.set(entity.slot as usize, false);
    }

    pub(super) fn facing(&self, entity: SlotHandle) -> u16 {
        self.anchors
            .get(entity.slot as usize)
            .and_then(Option::as_ref)
            .map_or(0, |u| u.facing)
    }

    pub(super) fn set_facing(&mut self, entity: SlotHandle, facing: u16) {
        if let Some(anchor) = self
            .anchors
            .get_mut(entity.slot as usize)
            .and_then(Option::as_mut)
        {
            anchor.facing = facing;
        }
    }
}

impl Sim {
    pub(super) fn actual_ground_occupant(&self, cell: CellCoord) -> Option<SlotHandle> {
        let entity = self.movement.occupancy.owner(cell)?;
        (self.is_alive_slot(entity)
            && (self.movement.occupancy.is_footprint(cell)
                || self.spatial_pose_slot(entity).is_some_and(|pose| {
                    pose.layer == Layer::Ground && pose.position.cell_floor() == cell
                })))
        .then_some(entity)
    }
    /// Suspend incompatible queued searches and wake them only on a profile edge.
    pub(super) fn ground_locomotor_changed(&mut self, entity: SlotHandle) {
        let Some(unit) = self.movement.units.get(entity.slot) else {
            return;
        };
        if unit.orders.is_empty() && unit.chase_destination.is_none() {
            return;
        }
        let compatible = self
            .effective_ground_locomotor(entity)
            .ok()
            .flatten()
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
            .zip(self.map.as_ref().and_then(|map| {
                map.cell(self.entities.positions[entity.slot as usize].cell_floor())
            }))
            .is_some_and(|(locomotor, terrain)| terrain_allows(Some(locomotor), terrain));
        let unit = self
            .movement
            .units
            .get_mut(entity.slot)
            .expect("checked unit");
        if compatible {
            if unit.surface_paused {
                self.movement.active.set(entity.slot as usize, true);
            }
        } else if unit.reserved.is_some() {
            self.movement.active.set(entity.slot as usize, true);
        } else {
            if let Some(request) = unit.request.take() {
                self.movement.requests.remove(&request);
            }
            unit.path.clear();
            unit.straight = false;
            unit.surface_paused = true;
            self.movement.active.set(entity.slot as usize, false);
        }
    }

    pub fn movement_status(&self, id: EntityId) -> Option<MovementStatus> {
        let entity = self.registry.get(id)?;
        if let Some(status) = self.air_movement_status(entity) {
            return Some(status);
        }
        if !self.is_alive_slot(entity) {
            return None;
        }
        Some(self.movement.units.get(entity.slot).map_or(
            MovementStatus {
                ready: true,
                arrivals: 0,
                cycles: 0,
            },
            |unit| MovementStatus {
                ready: unit.orders.is_empty(),
                arrivals: unit.arrivals,
                cycles: unit.cycles,
            },
        ))
    }
    pub fn movement_diagnostics(&self) -> &[MovementDiagnostic] {
        &self.movement.diagnostics
    }
    pub fn movement_work(&self) -> MovementWork {
        MovementWork {
            pending: self.movement.requests.len(),
            ..self.movement.work
        }
    }
    pub(super) fn advance_movement<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        self.update_combat_movement();
        let Some(map) = self.map.as_ref() else {
            return;
        };
        let mut previous = None;
        for _ in 0..PATHS_PER_FRAME {
            let Some(request) = self.movement.requests.pop_first() else {
                break;
            };
            self.movement.work.requests_out_of_order |= previous.is_some_and(|key| request < key);
            previous = Some(request);
            self.movement.work.requests += 1;
            let entity = request.1;
            let Some(locomotor) = self.effective_ground_locomotor(entity).ok().flatten() else {
                let unit = self.movement.units.get_mut(entity.slot).unwrap();
                unit.request = None;
                unit.surface_paused = true;
                self.movement.active.set(entity.slot as usize, false);
                continue;
            };
            let unit = self.movement.units.get_mut(entity.slot).unwrap();
            unit.request = None;
            let target = unit.chase_destination.unwrap_or_else(|| {
                unit.orders.front().unwrap().points[unit.orders.front().unwrap().index]
            });
            let start = self.movement.anchors[entity.slot as usize]
                .as_ref()
                .unwrap()
                .cell
                .unwrap();
            let occupancy = &self.movement.occupancy;
            let locomotor = &self.rules.locomotors[locomotor.0 as usize];
            if !map.cell(start).is_some_and(|cell| {
                cell.allows_surface(locomotor.surfaces.0)
                    && locomotor.speed_by_land[usize::from(cell.land_type)] > 0
            }) {
                unit.surface_paused = true;
                self.movement.active.set(entity.slot as usize, false);
                continue;
            }
            if locomotor.mode == Some(engine_schema::LocomotorMode::Teleport)
                && unit.reserved.is_none()
            {
                unit.path.clear();
                unit.path.push_back(target);
                unit.straight = false;
                continue;
            }
            if unit.reserved.is_none()
                && self.entities.positions[entity.slot as usize] != straight::center(start)
            {
                unit.path.clear();
                unit.path.push_back(start);
                unit.straight = true;
                continue;
            }
            let profile = SearchProfile {
                surfaces: locomotor.surfaces.0,
                speed_by_land: &locomotor.speed_by_land,
            };
            let mut remaining = SEARCH_LIMIT;
            let mut path = Err(SearchFailure::NoPath);
            let direct = unit.replans == 0
                && unit.reserved.is_none()
                && start != target
                && unit
                    .orders
                    .front()
                    .is_some_and(|order| order.kind == OrderKind::Move)
                && self.entities.positions[entity.slot as usize] == straight::center(start)
                && straight::trace(
                    straight::center(start),
                    straight::center(target),
                    &mut remaining,
                    |from, to| {
                        straight::open_cross(
                            map,
                            from,
                            to,
                            profile.surfaces,
                            profile.speed_by_land,
                            |cell| occupancy.owner(cell).is_some(),
                        )
                    },
                );
            if direct {
                unit.path.clear();
                unit.path.push_back(target);
                unit.straight = true;
                path = Ok(());
            } else {
                unit.straight = false;
            }
            if !direct && unit.replans > 0 {
                path = self.movement.search.find_path(
                    map,
                    (start, target),
                    &profile,
                    |cell| occupancy.owner(cell).is_some(),
                    &mut remaining,
                    &mut unit.path,
                );
            }
            if path == Err(SearchFailure::NoPath) {
                path = self.movement.search.find_path(
                    map,
                    (start, target),
                    &profile,
                    |_| false,
                    &mut remaining,
                    &mut unit.path,
                );
            }
            self.movement.work.search_pops += SEARCH_LIMIT - remaining;
            match path {
                Ok(()) => {}
                Err(error) => {
                    let persistent = unit.force_movement
                        || unit
                            .orders
                            .front()
                            .is_some_and(|order| order.kind == OrderKind::Guard);
                    if persistent {
                        unit.guard_retry_at =
                            Some(self.frame.saturating_add(u64::from(RETRY_LIMIT)));
                        if unit.chase_destination.is_some() {
                            unit.chase_attempt = unit.chase_attempt.wrapping_add(1);
                        }
                    } else {
                        unit.orders.pop_front();
                        unit.combat_target = None;
                        unit.combat_paused = false;
                        unit.chase_destination = None;
                        unit.chase_candidate_target = None;
                        unit.chase_attempt = 0;
                    }
                    unit.retries = 0;
                    unit.replans = 0;
                    if persistent || unit.orders.is_empty() {
                        self.movement.active.set(entity.slot as usize, false);
                    } else {
                        let request = (self.frame, entity);
                        unit.request = Some(request);
                        self.movement.requests.insert(request);
                    }
                    self.movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: self.registry.id(entity),
                        kind: match error {
                            SearchFailure::NoPath => MovementDiagnosticKind::NoPath,
                            SearchFailure::Budget => MovementDiagnosticKind::SearchBudget,
                        },
                    });
                    let armed = !self.rules.templates()
                        [self.entities.templates[entity.slot as usize].0 as usize]
                        .weapon_slots
                        .is_empty();
                    self.movement.combat.set(
                        entity.slot as usize,
                        unit.force_movement
                            || unit.orders.front().is_some_and(|order| {
                                order.kind == OrderKind::Guard
                                    || (armed && order.kind == OrderKind::AttackMove)
                            }),
                    );
                }
            }
        }
        self.plan_motion();
        let mut contact_budget = self.movement.contact_work_remaining;
        let mut deltas = std::mem::take(&mut self.movement.deltas);
        for &delta in &deltas {
            self.commit_motion(delta);
        }
        for MotionDelta { entity, action } in deltas.drain(..) {
            if let MotionAction::Contact { target, cell } = action {
                self.dispatch_contact::<TRACE>(
                    entity,
                    target,
                    cell,
                    &mut contact_budget,
                    frame_derived,
                    frame_fused,
                );
            }
            if let MotionAction::Blocked(Some(YieldRequest { from, to, next })) = action
                && self.movement.active.contains(entity.slot as usize)
                && self
                    .movement
                    .units
                    .get(entity.slot)
                    .is_some_and(|unit| unit.path.front() == Some(&to))
            {
                // Keep the requester's occupied cell and immediate route clear.
                let mut forbidden = [from, next.unwrap_or(from)];
                forbidden.sort_unstable();
                self.request_local_yield(entity, to, &forbidden);
            }
        }
        self.movement.deltas = deltas;
        self.movement.work.contact_checks = contact::CONTACT_WORK_PER_FRAME - contact_budget;
    }
}
impl Movement {
    pub(super) fn clear_diagnostics(&mut self) {
        self.diagnostics.clear();
        self.work = MovementWork::default();
        self.moved_this_frame.0.fill(0);
    }
}

#[cfg(test)]
mod storage_tests {
    use super::*;

    #[test]
    fn idle_entities_do_not_allocate_queues_and_reuse_clears_state() {
        let mut movement = Movement::new(None);
        let position = Position {
            x: SimFixed::from_bits(0),
            y: SimFixed::from_bits(0),
        };
        for slot in 0..MAX_ENTITIES as u32 {
            movement.spawn(
                SlotHandle {
                    slot,
                    generation: 0,
                },
                position,
            );
        }
        assert_eq!(movement.anchors.len(), MAX_ENTITIES);
        assert!(movement.units.values.is_empty());
        let old = SlotHandle {
            slot: 7,
            generation: 0,
        };
        movement.units.insert(
            old.slot,
            Unit {
                arrivals: 3,
                ..Unit::default()
            },
        );
        movement.moved_this_frame.set(7, true);
        movement.despawn(old);
        assert!(movement.moved_this_frame.contains(7));
        movement.register_entity_slot(7);
        assert!(!movement.moved_this_frame.contains(7));
        movement.spawn(
            SlotHandle {
                slot: 7,
                generation: 1,
            },
            position,
        );
        assert!(movement.units.get(7).is_none());
        assert_eq!(
            movement.facing(SlotHandle {
                slot: 7,
                generation: 1
            }),
            0
        );
    }
}
