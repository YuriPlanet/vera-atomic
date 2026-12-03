// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded patrol planning and resource discovery.
use std::collections::BTreeMap;

use engine_map::CellCoord;
use engine_schema::{TagId, TileResourceId};
use engine_sim::{Command, EntityId};

use super::{Context, DIRECTIONS, Unit, Work, distance, footprint, offset, open, resource_cells};

#[derive(Clone, Copy)]
struct Route {
    resource: TileResourceId,
    points: [CellCoord; 2],
    cycles: u64,
    last_cell: CellCoord,
    progress_frame: u64,
    retry_after: u64,
}

// A stationary or unreachable leg gets another route attempt on a bounded cadence.
const PATROL_RETRY_FRAMES: u64 = 64;
const PATROL_SCAN_PERIOD: u64 = 8;
const PATROL_SCAN_CELLS: usize = 64;

#[derive(Clone, Copy)]
struct Scan {
    resource: TileResourceId,
    depot: EntityId,
    first_depot: EntityId,
    center: CellCoord,
    radius: u16,
    ring: u16,
    edge: u16,
    next_frame: u64,
}

#[derive(Clone, Copy)]
struct ScanQuery {
    resource: TileResourceId,
    depot_tag: TagId,
    radius: u16,
    exclude: Option<CellCoord>,
}

#[derive(Default)]
pub(super) struct Patrol {
    routes: BTreeMap<EntityId, Route>,
    scans: BTreeMap<(EntityId, TileResourceId, TagId, u16), Scan>,
}

impl Patrol {
    pub(super) fn plan(
        &mut self,
        context: &Context<'_>,
        tag: TagId,
        resource: TileResourceId,
        depot: TagId,
        radius: u16,
        work: &mut Work,
    ) -> Option<Command> {
        for &unit in context.own() {
            if !work.spend() {
                return None;
            }
            if unit.blueprint || !context.has(unit, tag) {
                continue;
            }
            let Some(status) = context.sim.movement_status(unit.id) else {
                continue;
            };
            let previous = self.routes.get_mut(&unit.id).map(|route| {
                if unit.cell != route.last_cell {
                    route.last_cell = unit.cell;
                    route.progress_frame = context.frame;
                }
                *route
            });
            let stalled = previous.is_some_and(|route| {
                context.frame.saturating_sub(route.progress_frame) >= PATROL_RETRY_FRAMES
            });
            if previous
                .is_some_and(|old| old.resource == resource && context.frame < old.retry_after)
            {
                continue;
            }
            if !status.ready {
                let Some(old) = previous else {
                    continue;
                };
                if status.cycles <= old.cycles && !stalled {
                    continue;
                }
                if old.resource == resource {
                    if !work.spend() {
                        return None;
                    }
                    let has_stock = context
                        .sim
                        .tile_resource(old.points[0], resource)
                        .is_some_and(|amount| amount > 0);
                    if has_stock && !stalled {
                        continue;
                    }
                }
            }
            let exclude = previous
                .and_then(|old| (old.resource == resource && stalled).then_some(old.points[0]));
            let seeds = resource_cells(context, resource, work)?;
            let seed_route = route(context, unit, depot, radius, exclude, &seeds, work);
            let (fallback, scan_finished) = if seed_route.is_none() && work.0 >= 4 {
                let query = ScanQuery {
                    resource,
                    depot_tag: depot,
                    radius,
                    exclude,
                };
                let (cell, finished) = self.scan_resource(context, unit, query, work);
                (
                    cell.and_then(|cell| {
                        route(context, unit, depot, radius, exclude, &[cell], work)
                    }),
                    finished,
                )
            } else {
                (None, false)
            };
            let points = match seed_route.or(fallback) {
                Some(points) => points,
                None if work.0 > 0 && status.ready && stalled && scan_finished => {
                    let Some(old) = previous.filter(|old| old.resource == resource) else {
                        continue;
                    };
                    if !work.spend() {
                        return None;
                    }
                    if context
                        .sim
                        .tile_resource(old.points[0], resource)
                        .is_none_or(|amount| amount <= 0)
                    {
                        if let Some(old) = self.routes.get_mut(&unit.id) {
                            old.retry_after = context.frame.saturating_add(PATROL_SCAN_PERIOD);
                        }
                        continue;
                    }
                    old.points
                }
                None => {
                    if let Some(old) = self.routes.get_mut(&unit.id)
                        && old.resource == resource
                    {
                        old.retry_after = context.frame.saturating_add(PATROL_SCAN_PERIOD);
                    }
                    continue;
                }
            };
            // An order that was rejected or exhausted must not be reissued
            // immediately forever; preserve its progress timestamp so a stuck
            // resource leg can be replaced on the retry boundary.
            if previous.is_some_and(|old| old.resource == resource && old.points == points)
                && (!status.ready || !stalled)
            {
                continue;
            }
            // Generational IDs prevent recycled slots inheriting an old route. Bound
            // the application-side history even across an arbitrarily long match.
            if previous.is_none() && self.routes.len() >= engine_sim::MAX_ENTITIES {
                let mut stale = None;
                for &id in self.routes.keys() {
                    if !work.spend() {
                        return None;
                    }
                    if context.sim.owner(id) != Some(context.house)
                        || context.sim.position(id).is_none()
                    {
                        stale = Some(id);
                        break;
                    }
                }
                self.routes.remove(&stale?);
            }
            self.routes.insert(
                unit.id,
                Route {
                    resource,
                    points,
                    cycles: status.cycles,
                    last_cell: unit.cell,
                    progress_frame: context.frame,
                    retry_after: context.frame,
                },
            );
            return Some(Command::Patrol {
                house: context.house,
                entities: vec![unit.id],
                points: points.to_vec(),
                append: false,
            });
        }
        None
    }

    // Incremental diamond scan around a real owned depot. The cursor survives
    // evaluations, and each slice leaves most of the commander's work for
    // other policies. Only use this when no authored seed yields a route.
    fn scan_resource(
        &mut self,
        context: &Context<'_>,
        unit: Unit,
        query: ScanQuery,
        work: &mut Work,
    ) -> (Option<CellCoord>, bool) {
        let ScanQuery {
            resource,
            depot_tag,
            radius,
            exclude,
        } = query;
        let mut depots = Vec::new();
        for &depot in context.own() {
            if !work.spend() {
                return (None, false);
            }
            if !depot.blueprint && context.has(depot, depot_tag) {
                depots.push(depot);
            }
        }
        if depots.is_empty() {
            return (None, true);
        }
        let key = (unit.id, resource, depot_tag, radius);
        if !self.scans.contains_key(&key) && self.scans.len() >= engine_sim::MAX_ENTITIES {
            let mut stale = None;
            for &entry in self.scans.keys() {
                if !work.spend() {
                    return (None, false);
                }
                let id = entry.0;
                if context.sim.owner(id) != Some(context.house)
                    || context.sim.position(id).is_none()
                {
                    stale = Some(entry);
                    break;
                }
            }
            let Some(stale) = stale else {
                return (None, true);
            };
            self.scans.remove(&stale);
        }
        let current = self.scans.get(&key).copied();
        let index = current
            .and_then(|scan| depots.iter().position(|depot| depot.id == scan.depot))
            .unwrap_or(0);
        let depot = depots[index];
        let scan = self.scans.entry(key).or_insert(Scan {
            resource,
            depot: depot.id,
            first_depot: depot.id,
            center: depot.cell,
            radius,
            ring: 0,
            edge: 0,
            next_frame: context.frame,
        });
        if scan.resource != resource
            || scan.depot != depot.id
            || scan.center != depot.cell
            || scan.radius != radius
            || !depots.iter().any(|value| value.id == scan.first_depot)
        {
            *scan = Scan {
                resource,
                depot: depot.id,
                first_depot: depot.id,
                center: depot.cell,
                radius,
                ring: 0,
                edge: 0,
                next_frame: context.frame,
            };
        }
        if context.frame < scan.next_frame {
            return (None, false);
        }
        scan.next_frame = context.frame.saturating_add(PATROL_SCAN_PERIOD);
        let limit = PATROL_SCAN_CELLS.min(work.0 / 4);
        for _ in 0..limit {
            if !work.spend() {
                return (None, false);
            }
            let candidate = scan_cell(*scan);
            let finished = advance_scan(scan, &depots, index);
            let Some(cell) = candidate else {
                if finished {
                    return (None, scan.depot == scan.first_depot);
                }
                continue;
            };
            if Some(cell) != exclude
                && context
                    .map
                    .cell(cell)
                    .is_some_and(|terrain| !terrain.blocked)
                && context
                    .sim
                    .tile_resource(cell, resource)
                    .is_some_and(|amount| amount > 0)
            {
                return (Some(cell), false);
            }
            if finished {
                return (None, scan.depot == scan.first_depot);
            }
        }
        (None, false)
    }
}

fn scan_cell(scan: Scan) -> Option<CellCoord> {
    let r = i32::from(scan.ring);
    if r == 0 {
        return Some(scan.center);
    }
    let edge = i32::from(scan.edge);
    let side = edge / r;
    let step = edge % r;
    let (dx, dy) = match side {
        0 => (step, -r + step),
        1 => (r - step, step),
        2 => (-step, r - step),
        _ => (-r + step, -step),
    };
    offset(scan.center, dx, dy)
}

fn advance_scan(scan: &mut Scan, depots: &[Unit], index: usize) -> bool {
    let count = if scan.ring == 0 { 1 } else { scan.ring * 4 };
    scan.edge += 1;
    if scan.edge < count {
        return false;
    }
    scan.edge = 0;
    if scan.ring < scan.radius {
        scan.ring += 1;
        false
    } else {
        let next = depots[(index + 1) % depots.len()];
        scan.depot = next.id;
        scan.center = next.cell;
        scan.ring = 0;
        true
    }
}

fn route(
    context: &Context<'_>,
    unit: Unit,
    depot_tag: TagId,
    radius: u16,
    exclude: Option<CellCoord>,
    resources: &[CellCoord],
    work: &mut Work,
) -> Option<[CellCoord; 2]> {
    type RouteRank = (u64, u64, i32, i32, i32, i32);
    let mut best: Option<(RouteRank, [CellCoord; 2])> = None;
    for &depot in context.own() {
        if !work.spend() {
            return None;
        }
        if depot.blueprint || !context.has(depot, depot_tag) {
            continue;
        }
        let footprint = footprint(context, depot, work)?;
        for &resource_cell in resources {
            if !work.spend() {
                return None;
            }
            if Some(resource_cell) == exclude {
                continue;
            }
            if context
                .map
                .cell(resource_cell)
                .is_none_or(|cell| cell.blocked)
            {
                continue;
            }
            if distance(resource_cell, depot.cell) > u64::from(radius) {
                continue;
            }
            for &base_cell in &footprint {
                for (dx, dy) in DIRECTIONS {
                    let Some(destination) = offset(base_cell, dx, dy) else {
                        continue;
                    };
                    if !work.spend() {
                        return None;
                    }
                    let key = (
                        distance(unit.cell, resource_cell),
                        distance(resource_cell, destination),
                        resource_cell.y,
                        resource_cell.x,
                        destination.y,
                        destination.x,
                    );
                    if best.is_some_and(|(old, _)| old <= key) {
                        continue;
                    }
                    if open(context, destination, unit.id, work)? {
                        best = Some((key, [resource_cell, destination]));
                    }
                }
            }
        }
    }
    best.map(|(_, points)| points)
}
