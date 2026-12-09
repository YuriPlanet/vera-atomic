// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

mod air;
mod combat;
mod contact;
mod debug_view;
pub use debug_view::{DebugArc, DebugLease, DebugMovement, DebugPathStep};
mod arc_chain;
mod corner_arc;
mod formation;
mod frame;
mod handoff;
mod hash;
mod kinematics;
mod motion;
mod motion_arc;
mod motion_commit;
mod motion_reservation;
mod motion_straight;
mod motion_teleport;
mod motion_wide_arc;
mod occupancy;
mod orders;
mod path_cost;
mod path_search;
mod relocation;
mod residual;
mod route;
mod scatter;
pub(crate) mod straight;
mod subcell;
mod subcell_motion;
#[cfg(test)]
mod subcell_tests;
mod surface_motion;
#[cfg(test)]
mod travel_facing_tests;
mod yielding;

use super::path_queue::PathQueue;
use super::search::{SearchWorkspace, ZoneCache};
use super::storage::{BitSet, DenseSparseSet};
use super::*;
use occupancy::{MotionReservations, Occupancy};
use std::collections::VecDeque;
pub(crate) use subcell::{CellLease, CellSnapshot, GroundAccess, SubSlot, slot_center};

pub const PATHS_PER_FRAME: usize = 32;
const RETRY_LIMIT: u8 = 8;

pub(crate) fn is_ground_mode(mode: Option<engine_schema::LocomotorMode>) -> bool {
    matches!(
        mode,
        Some(engine_schema::LocomotorMode::Ground | engine_schema::LocomotorMode::Teleport)
    )
}

pub(crate) fn terrain_allows(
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
    pub surface_link_checks: usize,
    pub searches_by_urgency: [usize; 3],
    pub search_batch_peak: usize,
    pub search_batches: usize,
    pub threat_snapshot_builds: usize,
    pub search_parallel_batches: usize,
    pub corridor_searches: usize,
    pub corridor_fallbacks: usize,
    pub corridor_checks: usize,
    pub corridor_deferred: usize,
    pub corridor_detach_retries: usize,
    pub corridor_detach_successes: usize,
    pub path_cost_checks: usize,
    pub path_cost_cache_hits: usize,
    pub straight_checks: usize,
    pub pending: usize,
    pub candidate_checks: usize,
    pub zone_rejects: usize,
    pub zone_build_cells: usize,
    pub zone_build_deferred: usize,
    pub projection_checks: usize,
    pub smooth_checks: usize,
    pub orders_accepted: usize,
    pub requests_out_of_order: bool,
    pub yield_requests: usize,
    pub yield_candidate_checks: usize,
    pub yield_modifier_checks: usize,
    pub yield_modifier_budget_exhausted: bool,
    pub yields_awarded: usize,
    pub contact_checks: usize,
    pub contact_discovery_checks: usize,
    pub contact_dispatch_checks: usize,
    pub passage_checks: usize,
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
    threat_avoidance: Option<std::num::NonZeroU32>,
    surface: Option<engine_map::SurfaceId>,
    kind: OrderKind,
    index: usize,
    forward_yield_used: bool,
    near_yield_used: bool,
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
    placement: Option<CellLease>,
    facing: u16,
    nonexclusive: bool,
}
impl Anchor {
    fn cell(&self) -> Option<CellCoord> {
        self.placement.map(|lease| lease.cell)
    }
}
#[derive(Clone, Copy)]
struct ProjectedGoal {
    requested: CellCoord,
    effective: CellCoord,
}
#[derive(Clone, Default)]
struct Unit {
    path: route::Route,
    arc: Option<corner_arc::ArcProgress>,
    speed_fraction: i64,
    entry_heading: Option<u8>,
    straight: bool,
    projected_goal: Option<ProjectedGoal>,
    orders: VecDeque<Order>,
    request: Option<(u64, SlotHandle)>,
    retries: u16,
    replans: u8,
    reserved: Option<CellLease>,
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
}
impl Unit {
    fn reserved_cell(&self) -> Option<CellCoord> {
        self.reserved.map(|lease| lease.cell)
    }
    fn effective_path_goal(&self, requested: CellCoord) -> CellCoord {
        self.projected_goal
            .filter(|goal| goal.requested == requested)
            .map_or(requested, |goal| goal.effective)
    }
}
#[derive(Default)]
pub(crate) struct Movement {
    anchors: Vec<Option<Anchor>>,
    units: DenseSparseSet<Unit>,
    occupancy: Occupancy,
    active: BitSet,
    combat: BitSet,
    combat_cursor: Option<u32>,
    combat_slots: Vec<u32>,
    moved_this_frame: BitSet,
    requests: PathQueue,
    zones: ZoneCache,
    search_workers: Vec<SearchWorkspace>,
    search_jobs: Vec<path_search::PathTask>,
    search_worker_count: usize,
    picked: Vec<u32>,
    pick_stamp: u32,
    work: MovementWork,
    passage_budget: usize,
    diagnostics: Vec<MovementDiagnostic>,
    reservations: MotionReservations,
    deltas: Vec<MotionDelta>,
    contact_seen: Vec<Option<(u64, u32)>>,
    contact_track: contact::ContactTrack,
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
    Recenter {
        position: Position,
        arrived: bool,
    },
    Retreat {
        position: Position,
        arrived: bool,
    },
    CancelPendingYield,
    Blocked(Option<YieldRequest>),
    StraightBlocked,
    Contact {
        targets: contact::ContactTargets,
        node: engine_map::SurfaceNode,
        via_link: bool,
    },
    ContactDeferred,
    Teleport {
        lease: CellLease,
    },
    SurfaceLink {
        from: CellLease,
        to: CellLease,
    },
    ReleaseInvalidReservation {
        from: CellCoord,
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
        to: CellCoord,
        lease: CellLease,
        position: Position,
        facing: u16,
        reserve: bool,
        arrived: bool,
        begin_arc: Option<corner_arc::ArcProgress>,
    },
    ArcAdvance {
        position: Position,
        facing: u16,
        progress: corner_arc::ArcProgress,
        arrived: bool,
    },
    WideArc(motion_wide_arc::Traversal),
}

#[derive(Clone, Copy)]
struct YieldRequest {
    from: engine_map::SurfaceNode,
    to: engine_map::SurfaceNode,
    blocked: engine_map::SurfaceNode,
    lookahead: [Option<CellCoord>; 9],
}

pub(crate) fn ground_spawn_cell_at_center(position: Position) -> Option<CellCoord> {
    let x = position.x.to_bits();
    let y = position.y.to_bits();
    if (x & 0xffff_ffff) != 0x8000_0000 || (y & 0xffff_ffff) != 0x8000_0000 {
        return None;
    }
    Some(position.cell_floor())
}
impl Movement {
    pub(crate) fn register_entity_slot(&mut self, slot: u32) {
        self.moved_this_frame.set(slot as usize, false);
    }

    pub(crate) fn new(map: Option<Arc<StaticMap>>) -> Self {
        Self {
            occupancy: Occupancy::new(map),
            ..Self::default()
        }
    }
    pub(crate) fn can_spawn(&self, map: Option<&StaticMap>, position: Position) -> bool {
        let Some(map) = map else {
            return true;
        };
        ground_spawn_cell_at_center(position)
            .is_some_and(|cell| map.cell(cell).is_some_and(|c| !c.blocked) && !self.occupied(cell))
    }
    pub(crate) fn cell_available(&self, map: Option<&StaticMap>, cell: CellCoord) -> bool {
        map.is_some_and(|map| map.cell(cell).is_some_and(|c| !c.blocked)) && !self.occupied(cell)
    }
    pub(crate) fn cell_available_to(
        &self,
        map: Option<&StaticMap>,
        cell: CellCoord,
        entity: SlotHandle,
    ) -> bool {
        map.is_some_and(|map| map.cell(cell).is_some_and(|c| !c.blocked))
            && self.occupancy.whole_available(cell, Some(entity))
    }
    pub(crate) fn occupy_extra(&mut self, entity: SlotHandle, cell: CellCoord) {
        self.occupancy.insert(cell, entity);
        self.occupancy.mark_footprint(cell, entity);
    }
    pub(crate) fn mark_footprint_anchor(&mut self, entity: SlotHandle, cell: CellCoord) {
        self.occupancy.mark_footprint(cell, entity);
    }
    pub(crate) fn release_extra(&mut self, entity: SlotHandle, cell: CellCoord) {
        self.set_zone_structure(cell, false);
        self.occupancy.remove(cell, entity);
    }
    pub(crate) fn set_zone_structure(&mut self, cell: CellCoord, value: bool) {
        if self.occupancy.set_structural(cell, value) {
            self.zones.mark_structural_change(cell);
        }
    }
    pub(crate) fn has_anchor(&self, entity: SlotHandle) -> bool {
        self.anchors
            .get(entity.slot as usize)
            .is_some_and(Option::is_some)
    }
    pub(crate) fn in_transit(&self, entity: SlotHandle) -> bool {
        self.units
            .get(entity.slot)
            .is_some_and(|unit| unit.reserved.is_some())
    }
    fn occupied(&self, cell: CellCoord) -> bool {
        self.occupancy.any(cell)
    }
    pub(crate) fn occupant(&self, cell: CellCoord) -> Option<SlotHandle> {
        self.occupancy.owner(cell)
    }
    pub(crate) fn has_footprints(&self) -> bool {
        self.occupancy.has_footprints()
    }
    pub(crate) fn visit_footprints(
        &self,
        first: CellCoord,
        last: CellCoord,
        budget: &mut usize,
        visit: impl FnMut(CellCoord, SlotHandle) -> Result<(), ()>,
    ) -> Result<(), ()> {
        self.occupancy.visit_footprints(first, last, budget, visit)
    }
    pub(crate) fn spawn(&mut self, entity: SlotHandle, position: Position) {
        self.spawn_with_occupancy(entity, position, true);
    }

    pub(crate) fn spawn_nonexclusive_surface(
        &mut self,
        entity: SlotHandle,
        position: Position,
        surface: engine_map::SurfaceId,
    ) {
        self.spawn_with_occupancy(entity, position, false);
        if let Some(lease) = self.anchors[entity.slot as usize]
            .as_mut()
            .and_then(|anchor| anchor.placement.as_mut())
        {
            lease.surface = surface;
        }
    }

    pub(crate) fn spawn_with_occupancy(
        &mut self,
        entity: SlotHandle,
        position: Position,
        exclusive: bool,
    ) {
        let i = entity.slot as usize;
        if self.anchors.len() <= i {
            self.anchors.resize_with(i + 1, || None);
        }
        let cell = ground_spawn_cell_at_center(position);
        self.anchors[i] = Some(Anchor {
            placement: cell.map(|cell| CellLease {
                surface: engine_map::SurfaceId(0),
                cell,
                slot: SubSlot::Whole,
            }),
            nonexclusive: !exclusive,
            ..Anchor::default()
        });
        if exclusive && let Some(cell) = cell {
            self.occupancy.insert(cell, entity);
        }
    }
    pub(crate) fn despawn(&mut self, entity: SlotHandle) {
        self.forget_contact(entity);
        let anchor = self
            .anchors
            .get_mut(entity.slot as usize)
            .and_then(Option::take);
        let exclusive = anchor.as_ref().is_none_or(|anchor| !anchor.nonexclusive);
        if let Some(anchor) = anchor
            && exclusive
            && let Some(lease) = anchor.placement
        {
            self.release_lease(entity, lease);
        }
        if let Some(unit) = self.units.remove(entity.slot) {
            if exclusive && let Some(lease) = unit.reserved {
                self.release_lease(entity, lease);
            }
            if let Some(request) = unit.request {
                self.requests.remove(&request);
            }
        }
        self.active.set(entity.slot as usize, false);
        self.combat.set(entity.slot as usize, false);
    }

    pub(crate) fn facing(&self, entity: SlotHandle) -> u16 {
        self.anchors
            .get(entity.slot as usize)
            .and_then(Option::as_ref)
            .map_or(0, |u| u.facing)
    }

    pub(crate) fn set_facing(&mut self, entity: SlotHandle, facing: u16) {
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
    /// Test authored terrain and the mover's current permission for outside cells.
    pub(crate) fn path_cell_playable(
        &self,
        mover: SlotHandle,
        node: engine_map::SurfaceNode,
    ) -> bool {
        let Some(map) = self.map.as_deref() else {
            return false;
        };
        if map.surface_cell(node).is_none() {
            return false;
        }
        if !map.has_outside_playable_cells() {
            return true;
        }
        match map.is_playable(node.cell) {
            Some(true) => true,
            Some(false) => self
                .rules
                .pathfinding
                .outside_playable_tag
                .is_some_and(|tag| self.has_tag_slot(SlotTarget::Entity(mover), tag)),
            None => false,
        }
    }

    fn path_cross_playable(
        &self,
        mover: SlotHandle,
        from: engine_map::SurfaceNode,
        to: engine_map::SurfaceNode,
    ) -> bool {
        let Some(map) = self.map.as_deref() else {
            return false;
        };
        if !map.has_outside_playable_cells() {
            return true;
        }
        if !self.path_cell_playable(mover, to) {
            return false;
        }
        if self.rules.pathfinding.corner_mode != engine_schema::CornerMode::Loose
            && from.surface == to.surface
            && (i64::from(from.cell.x) - i64::from(to.cell.x)).abs() == 1
            && (i64::from(from.cell.y) - i64::from(to.cell.y)).abs() == 1
        {
            return [
                CellCoord {
                    x: from.cell.x,
                    y: to.cell.y,
                },
                CellCoord {
                    x: to.cell.x,
                    y: from.cell.y,
                },
            ]
            .into_iter()
            .all(|cell| {
                self.path_cell_playable(
                    mover,
                    engine_map::SurfaceNode {
                        surface: to.surface,
                        cell,
                    },
                )
            });
        }
        true
    }

    /// Configure parallel path-search workers without changing logical state.
    pub fn set_pathfinding_workers(&mut self, workers: usize) -> bool {
        if !(1..=8).contains(&workers) {
            return false;
        }
        self.movement.search_worker_count = workers;
        true
    }
    pub(super) fn ground_node_compatible(
        &self,
        entity: SlotHandle,
        node: engine_map::SurfaceNode,
    ) -> bool {
        let Some(map) = self.map.as_ref() else {
            return false;
        };
        let Some(locomotor) = self
            .effective_ground_locomotor(entity)
            .ok()
            .flatten()
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
        else {
            return false;
        };
        self.surface_enabled(node)
            && (locomotor.nav_clearance <= 1 || map.clearance(node) >= locomotor.nav_clearance)
            && map
                .surface_cell(node)
                .is_some_and(|terrain| terrain_allows(Some(locomotor), terrain))
    }

    /// Suspend incompatible queued searches and wake them only on a profile edge.
    pub(crate) fn ground_locomotor_changed(&mut self, entity: SlotHandle) {
        self.refresh_zone_structure(entity);
        let Some(unit) = self.movement.units.get_mut(entity.slot) else {
            return;
        };
        let had_arc = unit.arc.take().is_some();
        let projected = unit.projected_goal.take().is_some() || had_arc;
        if unit.orders.is_empty() && unit.chase_destination.is_none() {
            return;
        }
        let i = entity.slot as usize;
        let compatible = self.ground_node_compatible(
            entity,
            engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(self.entities.surfaces[i]),
                cell: self.entities.positions[i].cell_floor(),
            },
        );
        let unit = self
            .movement
            .units
            .get_mut(entity.slot)
            .expect("checked unit");
        if projected && unit.reserved.is_some() {
            // Finish or release the already occupied transition before replanning.
            unit.path.truncate(1);
        }
        if compatible {
            if projected && unit.reserved.is_none() {
                unit.path.clear();
                unit.straight = false;
                if unit.request.is_none() {
                    let request = (self.frame, entity);
                    unit.request = Some(request);
                    self.movement.requests.insert(request);
                }
                self.movement.active.set(entity.slot as usize, true);
            }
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
}
impl Movement {
    pub(crate) fn clear_diagnostics(&mut self) {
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
