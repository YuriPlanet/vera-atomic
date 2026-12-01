use super::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

pub const PATHS_PER_FRAME: usize = 32;
const RETRY_LIMIT: u8 = 8;
const SEARCH_LIMIT: usize = 100_000;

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
    Congested,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovementDiagnostic {
    pub frame: u64,
    pub entity: Option<EntityHandle>,
    pub kind: MovementDiagnosticKind,
}
#[derive(Clone)]
struct Order {
    points: Vec<CellCoord>,
    patrol: bool,
    index: usize,
}
#[derive(Default)]
struct Unit {
    cell: Option<CellCoord>,
    facing: u16,
    path: VecDeque<CellCoord>,
    orders: VecDeque<Order>,
    request: Option<(u64, EntityHandle)>,
    retries: u8,
    replans: u8,
    reserved: Option<CellCoord>,
    arrivals: u64,
    cycles: u64,
}
#[derive(Default)]
pub(super) struct Movement {
    units: Vec<Option<Unit>>,
    occupancy: BTreeSet<(CellCoord, EntityHandle)>,
    active: BTreeSet<EntityHandle>,
    requests: BTreeSet<(u64, EntityHandle)>,
    diagnostics: Vec<MovementDiagnostic>,
}

fn cell_of(position: Position) -> Option<CellCoord> {
    let x = position.x.to_bits();
    let y = position.y.to_bits();
    if (x & 0xffff_ffff) != 0x8000_0000 || (y & 0xffff_ffff) != 0x8000_0000 {
        return None;
    }
    Some(CellCoord {
        x: (x >> 32) as i32,
        y: (y >> 32) as i32,
    })
}
impl Movement {
    pub(super) fn can_spawn(&self, map: Option<&StaticMap>, position: Position) -> bool {
        let Some(map) = map else {
            return true;
        };
        cell_of(position)
            .is_some_and(|cell| map.cell(cell).is_some_and(|c| !c.blocked) && !self.occupied(cell))
    }
    fn occupied(&self, cell: CellCoord) -> bool {
        self.occupancy
            .range(
                (
                    cell,
                    EntityHandle {
                        slot: 0,
                        generation: 0,
                    },
                )..,
            )
            .next()
            .is_some_and(|(c, _)| *c == cell)
    }
    pub(super) fn spawn(&mut self, entity: EntityHandle, position: Position) {
        let i = entity.slot as usize;
        if self.units.len() <= i {
            self.units.resize_with(i + 1, || None);
        }
        let cell = cell_of(position);
        self.units[i] = Some(Unit {
            cell,
            ..Unit::default()
        });
        if let Some(cell) = cell {
            self.occupancy.insert((cell, entity));
        }
    }
    pub(super) fn despawn(&mut self, entity: EntityHandle) {
        if let Some(unit) = self
            .units
            .get_mut(entity.slot as usize)
            .and_then(Option::take)
        {
            if let Some(cell) = unit.cell {
                self.occupancy.remove(&(cell, entity));
            }
            if let Some(cell) = unit.reserved {
                self.occupancy.remove(&(cell, entity));
            }
            if let Some(request) = unit.request {
                self.requests.remove(&request);
            }
            self.active.remove(&entity);
        }
    }
    pub(super) fn facing(&self, entity: EntityHandle) -> u16 {
        self.units
            .get(entity.slot as usize)
            .and_then(Option::as_ref)
            .map_or(0, |u| u.facing)
    }
}

impl Sim {
    pub fn movement_status(&self, entity: EntityHandle) -> Option<MovementStatus> {
        if !self.is_alive(entity) {
            return None;
        }
        Some(
            self.movement
                .units
                .get(entity.slot as usize)
                .and_then(Option::as_ref)
                .map_or(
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
                ),
        )
    }
    pub fn movement_diagnostics(&self) -> &[MovementDiagnostic] {
        &self.movement.diagnostics
    }
    pub(super) fn issue_movement(
        &mut self,
        house: HouseId,
        entities: &[EntityHandle],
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
                if !self.is_alive(e) || self.owners[e.slot as usize] != house {
                    return true;
                }
                let template = &self.rules.templates()[self.templates[e.slot as usize].0 as usize];
                let Some(locomotor) = template.locomotor else {
                    return true;
                };
                if self.rules.locomotors[locomotor.0 as usize].mode
                    != Some(engine_schema::LocomotorMode::GroundTrack)
                {
                    return true;
                }
                let unit = self.movement.units[e.slot as usize].as_ref().unwrap();
                append
                    && unit.orders.iter().map(|o| o.points.len()).sum::<usize>() + points.len()
                        > MAX_WAYPOINTS
            })
        {
            self.reject_move();
            return;
        }
        let members = source.clone();
        source.sort_by_key(|e| {
            let c = self.movement.units[e.slot as usize]
                .as_ref()
                .unwrap()
                .cell
                .unwrap();
            (c.y, c.x, *e)
        });
        let cells: Vec<_> = source
            .iter()
            .map(|entity| {
                self.movement.units[entity.slot as usize]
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
        let available = |cell: CellCoord| {
            map.cell(cell).is_some_and(|c| !c.blocked)
                && self
                    .movement
                    .occupancy
                    .range(
                        (
                            cell,
                            EntityHandle {
                                slot: 0,
                                generation: 0,
                            },
                        )..,
                    )
                    .take_while(|(c, _)| *c == cell)
                    .all(|(_, owner)| members.binary_search(owner).is_ok())
        };
        let mut assigned = vec![Vec::with_capacity(points.len()); source.len()];
        for &target in points {
            let mut picked = BTreeSet::new();
            let mut destinations = vec![None; source.len()];
            for (i, cell) in cells.iter().enumerate() {
                let x = i64::from(target.x) + i64::from(cell.x) - center_x;
                let y = i64::from(target.y) + i64::from(cell.y) - center_y;
                if let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y)) {
                    let destination = CellCoord { x, y };
                    if available(destination) && picked.insert(destination) {
                        destinations[i] = Some(destination);
                    }
                }
            }
            let needed = source.len() - picked.len();
            let mut candidates = BinaryHeap::new();
            if needed > 0 {
                for (cell, terrain) in map.cells() {
                    if terrain.blocked || !available(cell) || picked.contains(&cell) {
                        continue;
                    }
                    let candidate = (distance(cell, target), cell.y, cell.x, cell);
                    if candidates.len() < needed {
                        candidates.push(candidate);
                    } else if candidates.peek().is_some_and(|worst| candidate < *worst) {
                        candidates.pop();
                        candidates.push(candidate);
                    }
                }
            }
            if candidates.len() < needed {
                self.reject_move();
                return;
            }
            let mut candidates = candidates
                .into_sorted_vec()
                .into_iter()
                .map(|candidate| candidate.3);
            for (assigned, destination) in assigned.iter_mut().zip(destinations) {
                assigned.push(destination.unwrap_or_else(|| candidates.next().unwrap()));
            }
        }
        for (entity, destinations) in source.into_iter().zip(assigned) {
            let unit = self.movement.units[entity.slot as usize].as_mut().unwrap();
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
            self.movement.active.insert(entity);
            if unit.path.is_empty() && unit.request.is_none() {
                let request = (self.frame, entity);
                unit.request = Some(request);
                self.movement.requests.insert(request);
            }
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
        let Some(map) = self.map.as_ref() else {
            return;
        };
        for _ in 0..PATHS_PER_FRAME {
            let Some(request) = self.movement.requests.pop_first() else {
                break;
            };
            let entity = request.1;
            let unit = self.movement.units[entity.slot as usize].as_mut().unwrap();
            unit.request = None;
            let target = unit.orders.front().unwrap().points[unit.orders.front().unwrap().index];
            let path = if unit.replans > 0 {
                find_path(
                    map,
                    unit.cell.unwrap(),
                    target,
                    Some(&self.movement.occupancy),
                )
                .or_else(|| find_path(map, unit.cell.unwrap(), target, None))
            } else {
                find_path(map, unit.cell.unwrap(), target, None)
            };
            match path {
                Some(path) => unit.path = path,
                None => {
                    unit.orders.pop_front();
                    unit.retries = 0;
                    unit.replans = 0;
                    if unit.orders.is_empty() {
                        self.movement.active.remove(&entity);
                    } else {
                        let request = (self.frame, entity);
                        unit.request = Some(request);
                        self.movement.requests.insert(request);
                    }
                    self.movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: Some(entity),
                        kind: MovementDiagnosticKind::NoPath,
                    });
                }
            }
        }
        let active: Vec<_> = self.movement.active.iter().copied().collect();
        for entity in active {
            let i = entity.slot as usize;
            let unit = self.movement.units[i].as_mut().unwrap();
            if unit.request.is_some() {
                continue;
            }
            if let Some(next) = unit.path.front().copied() {
                let current = unit.cell.unwrap();
                if unit.reserved.is_none()
                    && self
                        .movement
                        .occupancy
                        .range(
                            (
                                next,
                                EntityHandle {
                                    slot: 0,
                                    generation: 0,
                                },
                            )..,
                        )
                        .next()
                        .is_some_and(|(c, _)| *c == next)
                {
                    unit.retries += 1;
                    if unit.retries >= RETRY_LIMIT {
                        unit.retries = 0;
                        unit.path.clear();
                        unit.replans += 1;
                        if unit.replans >= RETRY_LIMIT {
                            unit.orders.pop_front();
                            unit.replans = 0;
                            if unit.orders.is_empty() {
                                self.movement.active.remove(&entity);
                            } else {
                                let request = (self.frame, entity);
                                unit.request = Some(request);
                                self.movement.requests.insert(request);
                            }
                        } else {
                            let request = (self.frame, entity);
                            unit.request = Some(request);
                            self.movement.requests.insert(request);
                        }
                        self.movement.diagnostics.push(MovementDiagnostic {
                            frame: self.frame,
                            entity: Some(entity),
                            kind: MovementDiagnosticKind::Congested,
                        });
                    }
                    continue;
                }
                if unit.reserved.is_none() {
                    self.movement.occupancy.insert((next, entity));
                    unit.reserved = Some(next);
                }
                let locomotor = self.rules.templates()[self.templates[i].0 as usize]
                    .locomotor
                    .unwrap();
                // Initialization validates speed; keep the arithmetic safe if that changes.
                let speed = self.rules.locomotors[locomotor.0 as usize]
                    .speed
                    .unwrap_or(0)
                    .clamp(0, 1i64 << 32);
                let position = &mut self.positions[i];
                let tx = (i64::from(next.x) << 32) + (1 << 31);
                let ty = (i64::from(next.y) << 32) + (1 << 31);
                let (x, y) = (position.x.to_bits(), position.y.to_bits());
                let dx = tx - x;
                let dy = ty - y;
                let step_x = dx.clamp(-speed, speed);
                let step_y = dy.clamp(-speed, speed);
                position.x = SimFixed::from_bits(x + step_x);
                position.y = SimFixed::from_bits(y + step_y);
                unit.facing = match (next.x - current.x, next.y - current.y) {
                    (1, 0) => 0,
                    (0, 1) => 16384,
                    (-1, 0) => 32768,
                    (0, -1) => 49152,
                    _ => unreachable!(),
                };
                if x + step_x == tx && y + step_y == ty {
                    self.movement.occupancy.remove(&(current, entity));
                    unit.reserved = None;
                    unit.cell = Some(next);
                    unit.path.pop_front();
                    unit.retries = 0;
                    unit.replans = 0;
                }
            }
            if unit.path.is_empty() && unit.request.is_none() {
                let current_target = unit.orders.front().map(|o| o.points[o.index]);
                if current_target != unit.cell {
                    let request = (self.frame, entity);
                    unit.request = Some(request);
                    self.movement.requests.insert(request);
                    continue;
                }
                unit.arrivals = unit.arrivals.saturating_add(1);
                let order = unit.orders.front_mut().unwrap();
                order.index += 1;
                if order.index == order.points.len() {
                    if order.patrol {
                        order.index = 0;
                        unit.cycles = unit.cycles.saturating_add(1);
                        if unit.orders.len() > 1 {
                            let patrol = unit.orders.pop_front().unwrap();
                            unit.orders.push_back(patrol);
                        }
                    } else {
                        unit.orders.pop_front();
                    }
                }
                if unit.orders.is_empty() {
                    self.movement.active.remove(&entity);
                } else {
                    let request = (self.frame, entity);
                    unit.request = Some(request);
                    self.movement.requests.insert(request);
                }
            }
        }
    }
}
impl Movement {
    pub(super) fn clear_diagnostics(&mut self) {
        self.diagnostics.clear();
    }
    pub(super) fn hash(&self, h: &mut super::hash::Fnv) {
        h.u64(self.units.len() as u64);
        for unit in &self.units {
            let Some(unit) = unit else {
                h.u8(0);
                continue;
            };
            h.u8(1);
            hash_cell_option(h, unit.cell);
            hash_cell_option(h, unit.reserved);
            h.u32(u32::from(unit.facing));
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
fn distance(a: CellCoord, b: CellCoord) -> u64 {
    (i64::from(a.x) - i64::from(b.x)).unsigned_abs()
        + (i64::from(a.y) - i64::from(b.y)).unsigned_abs()
}
#[derive(Clone, Copy)]
struct Visited {
    cell: CellCoord,
    cost: u64,
    parent: Option<CellCoord>,
}
impl PartialEq for Visited {
    fn eq(&self, other: &Self) -> bool {
        self.cell == other.cell
    }
}
impl Eq for Visited {}
impl Ord for Visited {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.cell.cmp(&other.cell)
    }
}
impl PartialOrd for Visited {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
fn find_path(
    map: &StaticMap,
    start: CellCoord,
    target: CellCoord,
    occupied: Option<&BTreeSet<(CellCoord, EntityHandle)>>,
) -> Option<VecDeque<CellCoord>> {
    if start != target
        && occupied.is_some_and(|set| {
            set.range(
                (
                    target,
                    EntityHandle {
                        slot: 0,
                        generation: 0,
                    },
                )..,
            )
            .next()
            .is_some_and(|(c, _)| *c == target)
        })
    {
        return None;
    }
    let mut open = BinaryHeap::new();
    let mut visited = BTreeSet::new();
    visited.insert(Visited {
        cell: start,
        cost: 0,
        parent: None,
    });
    open.push(Reverse((
        distance(start, target),
        distance(start, target),
        start,
    )));
    while let Some(Reverse((total, remaining, cell))) = open.pop() {
        let cost = total - remaining;
        let key = Visited {
            cell,
            cost: 0,
            parent: None,
        };
        if visited.get(&key).is_none_or(|v| v.cost != cost) {
            continue;
        }
        if cell == target {
            let mut path = VecDeque::new();
            let mut c = target;
            while c != start {
                path.push_front(c);
                c = visited
                    .get(&Visited {
                        cell: c,
                        cost: 0,
                        parent: None,
                    })?
                    .parent?;
            }
            return Some(path);
        }
        if visited.len() >= SEARCH_LIMIT {
            return None;
        }
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let (Some(x), Some(y)) = (cell.x.checked_add(dx), cell.y.checked_add(dy)) else {
                continue;
            };
            let next = CellCoord { x, y };
            if !map.can_cross(cell, next) {
                continue;
            }
            if occupied.is_some_and(|set| {
                set.range(
                    (
                        next,
                        EntityHandle {
                            slot: 0,
                            generation: 0,
                        },
                    )..,
                )
                .next()
                .is_some_and(|(c, _)| *c == next)
            }) {
                continue;
            }
            let new = Visited {
                cell: next,
                cost: cost + 1,
                parent: Some(cell),
            };
            if visited.get(&new).is_none_or(|v| new.cost < v.cost) {
                visited.replace(new);
                let remaining = distance(next, target);
                open.push(Reverse((new.cost + remaining, remaining, next)));
            }
        }
    }
    None
}
