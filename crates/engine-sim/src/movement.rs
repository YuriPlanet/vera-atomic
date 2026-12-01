use super::path_queue::PathQueue;
use super::search::{
    FORMATION_LIMIT, SEARCH_LIMIT, SearchFailure, SearchWorkspace, formation_candidates,
};
use super::storage::{BitSet, DenseSparseSet};
use super::*;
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
    patrol: bool,
    index: usize,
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
}
#[derive(Default)]
pub(super) struct Movement {
    anchors: Vec<Option<Anchor>>,
    units: DenseSparseSet<Unit>,
    occupancy: Occupancy,
    active: BitSet,
    requests: PathQueue,
    search: SearchWorkspace,
    picked: Vec<u32>,
    pick_stamp: u32,
    work: MovementWork,
    diagnostics: Vec<MovementDiagnostic>,
    reservations: MotionReservations,
    deltas: Vec<MotionDelta>,
}

#[derive(Default)]
struct MotionReservations {
    overrides: Vec<Option<bool>>,
    touched: Vec<usize>,
}

impl MotionReservations {
    fn start(&mut self, occupancy: &Occupancy) {
        self.overrides.resize(occupancy.owners.len(), None);
        for index in self.touched.drain(..) {
            self.overrides[index] = None;
        }
    }

    fn occupied(&self, occupancy: &Occupancy, cell: CellCoord) -> bool {
        let index = occupancy.index(cell);
        self.overrides[index].unwrap_or_else(|| occupancy.owners[index].is_some())
    }

    fn set(&mut self, occupancy: &Occupancy, cell: CellCoord, occupied: bool) {
        let index = occupancy.index(cell);
        if self.overrides[index].replace(occupied).is_none() {
            self.touched.push(index);
        }
    }
}

struct MotionDelta {
    entity: SlotHandle,
    action: MotionAction,
}

enum MotionAction {
    Ready,
    Blocked,
    Travel {
        from: CellCoord,
        to: CellCoord,
        position: Position,
        facing: u16,
        reserve: bool,
        arrived: bool,
    },
}

#[derive(Default)]
struct Occupancy {
    bounds: Option<engine_map::CellBounds>,
    owners: Vec<Option<SlotHandle>>,
}
impl Occupancy {
    fn new(bounds: Option<engine_map::CellBounds>) -> Self {
        Self {
            bounds,
            owners: vec![None; bounds.map_or(0, |b| b.len())],
        }
    }
    fn owner(&self, cell: CellCoord) -> Option<SlotHandle> {
        self.bounds
            .and_then(|b| b.index(cell))
            .and_then(|i| self.owners[i.as_usize()])
    }
    fn index(&self, cell: CellCoord) -> usize {
        self.bounds
            .and_then(|b| b.index(cell))
            .expect("occupied cell within map bounds")
            .as_usize()
    }
    fn insert(&mut self, cell: CellCoord, entity: SlotHandle) {
        let index = self.index(cell);
        assert!(self.owners[index].is_none(), "cell already occupied");
        self.owners[index] = Some(entity);
    }
    fn remove(&mut self, cell: CellCoord, entity: SlotHandle) {
        let index = self.index(cell);
        assert_eq!(self.owners[index], Some(entity), "occupancy owner mismatch");
        self.owners[index] = None;
    }
}

fn cell_of(position: Position) -> Option<CellCoord> {
    let x = position.x.to_bits();
    let y = position.y.to_bits();
    if (x & 0xffff_ffff) != 0x8000_0000 || (y & 0xffff_ffff) != 0x8000_0000 {
        return None;
    }
    Some(position.cell_floor())
}
impl Movement {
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
        cell_of(position)
            .is_some_and(|cell| map.cell(cell).is_some_and(|c| !c.blocked) && !self.occupied(cell))
    }
    fn occupied(&self, cell: CellCoord) -> bool {
        self.occupancy.owner(cell).is_some()
    }
    pub(super) fn spawn(&mut self, entity: SlotHandle, position: Position) {
        let i = entity.slot as usize;
        if self.anchors.len() <= i {
            self.anchors.resize_with(i + 1, || None);
        }
        let cell = cell_of(position);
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
    }

    pub(super) fn facing(&self, entity: SlotHandle) -> u16 {
        self.anchors
            .get(entity.slot as usize)
            .and_then(Option::as_ref)
            .map_or(0, |u| u.facing)
    }
}

impl Sim {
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
                    unit.orders.iter().map(|o| o.points.len()).sum::<usize>()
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
                unit.retries = 0;
                unit.replans = 0;
            }
            unit.orders.push_back(Order {
                points: destinations,
                patrol,
                index: 0,
            });
            self.movement.active.set(entity.slot as usize, true);
            if unit.path.is_empty() && unit.request.is_none() {
                let request = (self.frame, entity);
                unit.request = Some(request);
                self.movement.requests.insert(request);
            }
        }
        self.movement.work.orders_accepted += 1;
    }
    fn reject_move(&mut self) {
        self.movement.diagnostics.push(MovementDiagnostic {
            frame: self.frame,
            entity: None,
            kind: MovementDiagnosticKind::Rejected,
        });
    }
    pub(super) fn advance_movement(&mut self) {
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
            let target = unit.orders.front().unwrap().points[unit.orders.front().unwrap().index];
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
                    unit.orders.pop_front();
                    unit.retries = 0;
                    unit.replans = 0;
                    if unit.orders.is_empty() {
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
                }
            }
        }
        self.plan_motion();
        let mut deltas = std::mem::take(&mut self.movement.deltas);
        for delta in deltas.drain(..) {
            self.commit_motion(delta);
        }
        self.movement.deltas = deltas;
    }

    fn plan_motion(&mut self) {
        let movement = &mut self.movement;
        movement.reservations.start(&movement.occupancy);
        for (word, &bits) in movement.active.0.iter().enumerate() {
            let mut active = bits;
            while active != 0 {
                let i = word * 64 + active.trailing_zeros() as usize;
                active &= active - 1;
                let entity = SlotHandle {
                    slot: i as u32,
                    generation: self.entities.generations[i],
                };
                let unit = movement.units.get(i as u32).expect("active unit");
                if unit.request.is_some() {
                    continue;
                }
                let action = if let Some(to) = unit.path.front().copied() {
                    let from = movement.anchors[i]
                        .as_ref()
                        .unwrap()
                        .cell
                        .expect("unit has a ground anchor");
                    let reserve = unit.reserved.is_none();
                    if reserve && movement.reservations.occupied(&movement.occupancy, to) {
                        MotionAction::Blocked
                    } else {
                        if reserve {
                            movement.reservations.set(&movement.occupancy, to, true);
                        }
                        let locomotor = self.rules.templates()
                            [self.entities.templates[i].0 as usize]
                            .locomotor
                            .expect("active unit has a locomotor");
                        let speed = self.rules.locomotors[locomotor.0 as usize]
                            .speed
                            .unwrap_or(0)
                            .clamp(0, 1i64 << 32);
                        let tx = (i64::from(to.x) << 32) + (1 << 31);
                        let ty = (i64::from(to.y) << 32) + (1 << 31);
                        let (x, y) = (
                            self.entities.positions[i].x.to_bits(),
                            self.entities.positions[i].y.to_bits(),
                        );
                        let x = x + (tx - x).clamp(-speed, speed);
                        let y = y + (ty - y).clamp(-speed, speed);
                        let arrived = x == tx && y == ty;
                        if arrived {
                            movement.reservations.set(&movement.occupancy, from, false);
                        }
                        let facing = match (to.x - from.x, to.y - from.y) {
                            (1, 0) => 0,
                            (0, 1) => 16384,
                            (-1, 0) => 32768,
                            (0, -1) => 49152,
                            _ => unreachable!("path moves to a neighboring cell"),
                        };
                        MotionAction::Travel {
                            from,
                            to,
                            position: Position {
                                x: SimFixed::from_bits(x),
                                y: SimFixed::from_bits(y),
                            },
                            facing,
                            reserve,
                            arrived,
                        }
                    }
                } else {
                    MotionAction::Ready
                };
                movement.deltas.push(MotionDelta { entity, action });
            }
        }
    }

    fn commit_motion(&mut self, delta: MotionDelta) {
        let MotionDelta { entity, action } = delta;
        let i = entity.slot as usize;
        let movement = &mut self.movement;
        let unit = movement.units.get_mut(i as u32).expect("active unit");
        let anchor = movement.anchors[i].as_mut().expect("active anchor");
        match action {
            MotionAction::Blocked => {
                unit.retries += 1;
                if unit.retries >= RETRY_LIMIT {
                    unit.retries = 0;
                    unit.path.clear();
                    unit.replans += 1;
                    if unit.replans >= RETRY_LIMIT {
                        unit.orders.pop_front();
                        unit.replans = 0;
                    }
                    if unit.orders.is_empty() {
                        movement.active.set(i, false);
                    } else {
                        let request = (self.frame, entity);
                        unit.request = Some(request);
                        movement.requests.insert(request);
                    }
                    movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: self.registry.id(entity),
                        kind: MovementDiagnosticKind::Congested,
                    });
                }
                return;
            }
            MotionAction::Ready => {}
            MotionAction::Travel {
                from,
                to,
                position,
                facing,
                reserve,
                arrived,
            } => {
                if reserve {
                    movement.occupancy.insert(to, entity);
                    unit.reserved = Some(to);
                }
                self.entities.positions[i] = position;
                anchor.facing = facing;
                if arrived {
                    movement.occupancy.remove(from, entity);
                    unit.reserved = None;
                    anchor.cell = Some(to);
                    unit.path.pop_front();
                    unit.retries = 0;
                    unit.replans = 0;
                }
            }
        }
        if !unit.path.is_empty() || unit.request.is_some() {
            return;
        }
        let current_target = unit.orders.front().map(|order| order.points[order.index]);
        if current_target != anchor.cell {
            let request = (self.frame, entity);
            unit.request = Some(request);
            movement.requests.insert(request);
            return;
        }
        unit.arrivals = unit.arrivals.saturating_add(1);
        let order = unit.orders.front_mut().expect("active unit has an order");
        order.index += 1;
        if order.index == order.points.len() {
            if order.patrol {
                order.index = 0;
                unit.cycles = unit.cycles.saturating_add(1);
                if unit.orders.len() > 1 {
                    let patrol = unit.orders.pop_front().expect("front patrol");
                    unit.orders.push_back(patrol);
                }
            } else {
                unit.orders.pop_front();
            }
        }
        if unit.orders.is_empty() {
            movement.active.set(i, false);
        } else {
            let request = (self.frame, entity);
            unit.request = Some(request);
            movement.requests.insert(request);
        }
    }
}
impl Movement {
    pub(super) fn clear_diagnostics(&mut self) {
        self.diagnostics.clear();
        self.work = MovementWork::default();
    }
    pub(super) fn hash(&self, h: &mut super::hash::Fnv) {
        h.u64(self.anchors.len() as u64);
        for (slot, anchor) in self.anchors.iter().enumerate() {
            let Some(anchor) = anchor else {
                h.u8(0);
                continue;
            };
            let default = Unit::default();
            let unit = self.units.get(slot as u32).unwrap_or(&default);
            h.u8(1);
            hash_cell_option(h, anchor.cell);
            hash_cell_option(h, unit.reserved);
            h.u32(u32::from(anchor.facing));
            h.u8(unit.retries);
            h.u8(unit.replans);
            h.u64(unit.arrivals);
            h.u64(unit.cycles);
            match unit.request {
                Some((frame, entity)) => {
                    h.u8(1);
                    h.u64(frame);
                    h.u32(entity.slot);
                    h.u32(entity.generation);
                }
                None => h.u8(0),
            }
            h.u64(unit.path.len() as u64);
            for &cell in &unit.path {
                hash_cell(h, cell);
            }
            h.u64(unit.orders.len() as u64);
            for order in &unit.orders {
                h.u8(u8::from(order.patrol));
                h.u64(order.index as u64);
                h.u64(order.points.len() as u64);
                for &cell in &order.points {
                    hash_cell(h, cell);
                }
            }
        }
    }
}
fn hash_cell(h: &mut super::hash::Fnv, cell: CellCoord) {
    h.i64(i64::from(cell.x));
    h.i64(i64::from(cell.y));
}
fn hash_cell_option(h: &mut super::hash::Fnv, cell: Option<CellCoord>) {
    match cell {
        Some(cell) => {
            h.u8(1);
            hash_cell(h, cell);
        }
        None => h.u8(0),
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
        movement.despawn(old);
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
