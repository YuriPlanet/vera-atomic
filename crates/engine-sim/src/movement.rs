// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

mod combat;
mod hash;
mod motion;
mod occupancy;
mod relocation;
mod yielding;

use super::path_queue::PathQueue;
use super::search::{
    FORMATION_LIMIT, SEARCH_LIMIT, SearchFailure, SearchWorkspace, formation_candidates,
};
use super::storage::{BitSet, DenseSparseSet};
use super::*;
use occupancy::{MotionReservations, Occupancy};
use std::collections::VecDeque;

pub const PATHS_PER_FRAME: usize = 32;
const RETRY_LIMIT: u8 = 8;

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
#[derive(Default)]
struct Unit {
    path: VecDeque<CellCoord>,
    orders: VecDeque<Order>,
    request: Option<(u64, SlotHandle)>,
    retries: u8,
    replans: u8,
    reserved: Option<CellCoord>,
    arrivals: u64,
    cycles: u64,
    combat_target: Option<SlotHandle>,
    chase_destination: Option<CellCoord>,
    chase_candidate_target: Option<(CellCoord, bool)>,
    chase_attempt: u8,
    combat_paused: bool,
    force_movement: bool,
    guard_retry_at: Option<u64>,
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
}

#[derive(Clone, Copy)]
struct MotionDelta {
    entity: SlotHandle,
    action: MotionAction,
}

#[derive(Clone, Copy)]
enum MotionAction {
    Ready,
    CancelPendingYield,
    Blocked(Option<YieldRequest>),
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
    #[cfg(test)]
    pub(super) fn occupant(&self, cell: CellCoord) -> Option<SlotHandle> {
        self.occupancy.owner(cell)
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
}

impl Sim {
    /// Resolve once against existing occupancy and cells claimed by this bucket.
    pub(super) fn preflight_single_movement(
        &self,
        entity: SlotHandle,
        target: CellCoord,
        claims: &[CellCoord],
        remaining: &mut usize,
    ) -> Result<Option<CellCoord>, ()> {
        let Some(map) = self.map.as_ref() else {
            return Ok(None);
        };
        if !self.is_alive_slot(entity)
            || !self.can_move_topology(entity)
            || !map.cell(target).is_some_and(|cell| !cell.blocked)
        {
            return Ok(None);
        }
        let template =
            &self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize];
        if template
            .locomotor
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
            .is_none_or(|locomotor| {
                locomotor.mode != Some(engine_schema::LocomotorMode::GroundTrack)
            })
            || self
                .movement
                .anchors
                .get(entity.slot as usize)
                .and_then(Option::as_ref)
                .and_then(|anchor| anchor.cell)
                .is_none()
        {
            return Ok(None);
        }
        let available = |cell| {
            claims.binary_search(&cell).is_err()
                && map.cell(cell).is_some_and(|c| !c.blocked)
                && self
                    .movement
                    .occupancy
                    .owner(cell)
                    .is_none_or(|owner| owner == entity)
        };
        let Some(bounds) = map.bounds() else {
            return Ok(None);
        };
        let mut found = None;
        let mut checked = 0;
        let mut exhausted = false;
        let mut visit = |cell| {
            if *remaining == 0 || checked == FORMATION_LIMIT {
                exhausted = true;
                return false;
            }
            *remaining -= 1;
            checked += 1;
            if available(cell) {
                found = Some(cell);
            }
            found.is_none()
        };
        if visit(target) {
            formation_candidates(bounds, target, visit);
        }
        if exhausted { Err(()) } else { Ok(found) }
    }
    pub fn movement_status(&self, id: EntityId) -> Option<MovementStatus> {
        let entity = self.registry.get(id)?;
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
    pub(super) fn issue_movement(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        points: &[CellCoord],
        append: bool,
        patrol: bool,
    ) {
        self.issue_movement_kind(
            house,
            entities,
            points,
            append,
            if patrol {
                OrderKind::Patrol
            } else {
                OrderKind::Move
            },
        );
    }

    fn issue_movement_kind(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        points: &[CellCoord],
        append: bool,
        kind: OrderKind,
    ) {
        let Some(map) = self.map.as_ref() else {
            self.reject_move();
            return;
        };
        if house.0 as usize >= self.houses.len()
            || entities.is_empty()
            || points.is_empty()
            || points.len() > MAX_WAYPOINTS
            || points
                .iter()
                .any(|&p| !map.cell(p).is_some_and(|c| !c.blocked))
        {
            self.reject_move();
            return;
        }
        let mut source = entities.to_vec();
        source.sort_unstable();
        if source.windows(2).any(|w| w[0] == w[1])
            || source.iter().any(|&e| {
                if !self.is_alive_slot(e) || self.entities.owners[e.slot as usize] != house {
                    return true;
                }
                if !self.can_move_topology(e) {
                    return true;
                }
                if self
                    .movement
                    .anchors
                    .get(e.slot as usize)
                    .and_then(Option::as_ref)
                    .and_then(|anchor| anchor.cell)
                    .is_none()
                {
                    return true;
                }
                let template =
                    &self.rules.templates()[self.entities.templates[e.slot as usize].0 as usize];
                let Some(locomotor) = template.locomotor else {
                    return true;
                };
                if self.rules.locomotors[locomotor.0 as usize].mode
                    != Some(engine_schema::LocomotorMode::GroundTrack)
                {
                    return true;
                }
                let queued = self.movement.units.get(e.slot).map_or(0, |unit| {
                    unit.orders
                        .iter()
                        .filter(|o| {
                            matches!(
                                o.kind,
                                OrderKind::Move
                                    | OrderKind::Patrol
                                    | OrderKind::AttackMove
                                    | OrderKind::Guard
                            )
                        })
                        .map(|o| o.points.len())
                        .sum::<usize>()
                });
                append && queued + points.len() > MAX_WAYPOINTS
            })
        {
            self.reject_move();
            return;
        }
        let members = source.clone();
        source.sort_by_key(|e| {
            let c = self.movement.anchors[e.slot as usize]
                .as_ref()
                .unwrap()
                .cell
                .unwrap();
            (c.y, c.x, *e)
        });
        let cells: Vec<_> = source
            .iter()
            .map(|entity| {
                self.movement.anchors[entity.slot as usize]
                    .as_ref()
                    .unwrap()
                    .cell
                    .unwrap()
            })
            .collect();
        let min_x = cells.iter().map(|c| c.x).min().unwrap();
        let max_x = cells.iter().map(|c| c.x).max().unwrap();
        let min_y = cells.iter().map(|c| c.y).min().unwrap();
        let max_y = cells.iter().map(|c| c.y).max().unwrap();
        let center_x = (i64::from(min_x) + i64::from(max_x)).div_euclid(2);
        let center_y = (i64::from(min_y) + i64::from(max_y)).div_euclid(2);
        let bounds = map
            .bounds()
            .expect("orders have valid points on a nonempty map");
        let occupancy = &self.movement.occupancy;
        let available = |cell: CellCoord| {
            map.cell(cell).is_some_and(|c| !c.blocked)
                && occupancy
                    .owner(cell)
                    .is_none_or(|owner| members.binary_search(&owner).is_ok())
        };
        self.movement.picked.resize(bounds.len(), 0);
        let mut assigned = vec![Vec::with_capacity(points.len()); source.len()];
        for &target in points {
            if self.movement.pick_stamp == u32::MAX {
                self.movement.picked.fill(0);
                self.movement.pick_stamp = 0;
            }
            self.movement.pick_stamp += 1;
            let stamp = self.movement.pick_stamp;
            let picked = &mut self.movement.picked;
            let mut destinations = vec![None; source.len()];
            let mut needed = source.len();
            let mut checked = 0;
            for (i, cell) in cells.iter().enumerate() {
                let x = i64::from(target.x) + i64::from(cell.x) - center_x;
                let y = i64::from(target.y) + i64::from(cell.y) - center_y;
                if let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y))
                    && let Some(index) = bounds.index(CellCoord { x, y })
                {
                    let destination = CellCoord { x, y };
                    checked += 1;
                    if picked[index.as_usize()] != stamp && available(destination) {
                        picked[index.as_usize()] = stamp;
                        destinations[i] = Some(destination);
                        needed -= 1;
                    }
                }
            }
            let mut candidates = Vec::with_capacity(needed);
            let mut exhausted = false;
            if needed > 0 {
                formation_candidates(bounds, target, |cell| {
                    if checked == FORMATION_LIMIT {
                        exhausted = true;
                        return false;
                    }
                    checked += 1;
                    let index = bounds.index(cell).expect("local candidate is inside grid");
                    if picked[index.as_usize()] != stamp && available(cell) {
                        candidates.push(cell);
                    }
                    candidates.len() < needed
                });
            }
            self.movement.work.candidate_checks += checked;
            if candidates.len() < needed {
                self.movement.diagnostics.push(MovementDiagnostic {
                    frame: self.frame,
                    entity: None,
                    kind: if exhausted {
                        MovementDiagnosticKind::FormationBudget
                    } else {
                        MovementDiagnosticKind::FormationFull
                    },
                });
                return;
            }
            let mut candidates = candidates.into_iter();
            for (assigned, destination) in assigned.iter_mut().zip(destinations) {
                assigned.push(destination.unwrap_or_else(|| candidates.next().unwrap()));
            }
        }
        for (entity, destinations) in source.into_iter().zip(assigned) {
            let armed = !self.rules.templates()
                [self.entities.templates[entity.slot as usize].0 as usize]
                .weapon_slots
                .is_empty();
            let entity_kind = if kind == OrderKind::AttackMove && !armed {
                OrderKind::Move
            } else {
                kind
            };
            self.install_movement_order(entity, destinations, append, entity_kind);
        }
        self.movement.work.orders_accepted += 1;
    }

    pub(super) fn commit_prepared_movement(&mut self, entity: SlotHandle, destination: CellCoord) {
        self.install_movement_order(entity, vec![destination], false, OrderKind::Move);
        self.movement.work.orders_accepted += 1;
    }

    fn install_movement_order(
        &mut self,
        entity: SlotHandle,
        points: Vec<CellCoord>,
        append: bool,
        kind: OrderKind,
    ) {
        if !append {
            self.clear_force_attack(entity);
        }
        self.movement.cancel_pending_yield(entity);
        if self.movement.units.get(entity.slot).is_none() {
            self.movement.units.insert(entity.slot, Unit::default());
        }
        let unit = self.movement.units.get_mut(entity.slot).unwrap();
        if !append {
            if let Some(request) = unit.request.take() {
                self.movement.requests.remove(&request);
            }
            if unit.reserved.is_some() {
                unit.path.truncate(1);
            } else {
                unit.path.clear();
            }
            unit.orders.clear();
            unit.combat_target = None;
            unit.chase_destination = None;
            unit.chase_candidate_target = None;
            unit.chase_attempt = 0;
            unit.combat_paused = false;
            unit.force_movement = false;
            unit.guard_retry_at = None;
            unit.retries = 0;
            unit.replans = 0;
        }
        if append
            && unit.force_movement
            && unit
                .orders
                .front()
                .is_some_and(|order| order.kind == OrderKind::ForceHold)
        {
            unit.orders.pop_front();
        }
        unit.orders.push_back(Order {
            points,
            kind,
            index: 0,
        });
        let armed = !self.rules.templates()
            [self.entities.templates[entity.slot as usize].0 as usize]
            .weapon_slots
            .is_empty();
        self.movement.combat.set(
            entity.slot as usize,
            unit.force_movement
                || unit.orders.front().is_some_and(|order| {
                    order.kind == OrderKind::Guard || (armed && order.kind == OrderKind::AttackMove)
                }),
        );
        self.movement.active.set(entity.slot as usize, true);
        if unit.path.is_empty() && unit.request.is_none() {
            let request = (self.frame, entity);
            unit.request = Some(request);
            self.movement.requests.insert(request);
        }
    }
    fn reject_move(&mut self) {
        self.movement.diagnostics.push(MovementDiagnostic {
            frame: self.frame,
            entity: None,
            kind: MovementDiagnosticKind::Rejected,
        });
    }
    pub(super) fn advance_movement(&mut self) {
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
            let entity = request.1;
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
            let mut remaining = SEARCH_LIMIT;
            let mut path = Err(SearchFailure::NoPath);
            if unit.replans > 0 {
                path = self.movement.search.find_path(
                    map,
                    start,
                    target,
                    |cell| occupancy.owner(cell).is_some(),
                    &mut remaining,
                    &mut unit.path,
                );
            }
            if path == Err(SearchFailure::NoPath) {
                path = self.movement.search.find_path(
                    map,
                    start,
                    target,
                    |_| false,
                    &mut remaining,
                    &mut unit.path,
                );
            }
            self.movement.work.requests += 1;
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
        let mut deltas = std::mem::take(&mut self.movement.deltas);
        for &delta in &deltas {
            self.commit_motion(delta);
        }
        for MotionDelta { entity, action } in deltas.drain(..) {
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
