// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A single ground path search against the shared frame view.

use super::*;
use crate::search::{
    ChunkCorridor, PathCostCache, SearchFailure, SearchProfile, SearchWorkspace, smooth_path,
};

#[derive(Clone, Copy)]
pub(super) struct PathJob {
    pub entity: SlotHandle,
    pub house: HouseId,
    pub start: CellCoord,
    pub requested: CellCoord,
    pub target: CellCoord,
    pub old_claim: Option<CellCoord>,
    pub locomotor: usize,
    pub nonexclusive: bool,
    pub urgency: usize,
    pub direct: bool,
    pub dynamic_unreachable: bool,
    pub projected: Result<CellCoord, SearchFailure>,
    pub remaining: usize,
    pub probe: Option<DirectProbe>,
    pub diagnose_static: bool,
    pub surface: Option<(engine_map::SurfaceNode, engine_map::SurfaceNode, Option<u8>)>,
}

#[derive(Clone, Copy)]
pub(super) struct DirectProbe {
    pub clear: bool,
    pub remaining: usize,
    pub trace_work: usize,
    pub cost_checks: usize,
}

pub(super) struct PathTask {
    pub job: PathJob,
    pub corridor: Option<ChunkCorridor>,
    pub weighted_graph: Option<crate::search::FrozenSurfaceGraph>,
}

pub(super) struct PathResult {
    pub job: PathJob,
    pub route: super::route::Route,
    pub result: Result<(), SearchFailure>,
    pub direct: bool,
    pub dynamic_blocked: bool,
    pub static_unreachable: Option<bool>,
    pub remaining: usize,
    pub ran_astar: bool,
    pub corridor_search: bool,
    pub corridor_fallback: bool,
    pub detached_retries: usize,
    pub detached_successes: usize,
    pub cost_checks: usize,
    pub cache_hits: usize,
    pub trace_work: usize,
    pub smooth_checks: usize,
    pub astar_pops: usize,
    pub link_checks: usize,
}

/// A shared straight segment preserves its current slot offset at every cell.
/// Whole-cell and nonexclusive movement retain their existing center geometry.
fn direct_geometry(
    sim: &Sim,
    job: PathJob,
    access: GroundAccess,
) -> Option<(Position, Position, Option<SubSlot>)> {
    if job.nonexclusive || access.slots == engine_schema::SubCellSlots::One {
        return Some((
            straight::center(job.start),
            straight::center(job.target),
            None,
        ));
    }
    let placement = sim.movement.anchors[job.entity.slot as usize]
        .as_ref()?
        .placement?;
    if placement.cell != job.start {
        return None;
    }
    let destination = subcell::slot_center(
        CellLease {
            surface: engine_map::SurfaceId(0),
            cell: job.target,
            slot: placement.slot,
        },
        access.slots,
    )?;
    Some((
        sim.entities.positions[job.entity.slot as usize],
        destination,
        Some(placement.slot),
    ))
}

struct DirectBudget<'a> {
    remaining: &'a std::cell::Cell<usize>,
    checks: &'a std::cell::Cell<usize>,
}

fn direct_blocked(
    sim: &Sim,
    job: PathJob,
    access: GroundAccess,
    preferred: Option<SubSlot>,
    to: CellCoord,
    cell: CellCoord,
    budget: &DirectBudget<'_>,
) -> bool {
    if job.nonexclusive {
        return false;
    }
    if cell != to {
        return sim.movement.cell_occupied(cell);
    }
    // Another occupant in a transit cell can lie on the continuous ray even
    // when the mover's own sub-slot is free. Let ordinary step arbitration
    // handle that case. A compatible final target may still be shared.
    if preferred.is_some() && cell != job.target && sim.movement.cell_occupied(cell) {
        let Some(left) = budget.remaining.get().checked_sub(1) else {
            return true;
        };
        budget.remaining.set(left);
        budget.checks.set(budget.checks.get() + 1);
        if sim
            .movement
            .occupants(cell)
            .into_iter()
            .flatten()
            .any(|occupant| occupant != job.entity)
        {
            return true;
        }
    }
    sim.movement
        .select_lease(cell, access, Some(job.entity), preferred)
        .is_none_or(|lease| preferred.is_some_and(|slot| lease.slot != slot))
}

fn cached_cost(
    sim: &Sim,
    context: &path_cost::PathCostContext<'_>,
    cell: CellCoord,
    remaining: &mut usize,
    checks: &mut usize,
    hits: &std::cell::Cell<usize>,
    cache: &mut PathCostCache,
) -> Result<Option<(u64, u64)>, SearchFailure> {
    let Some(index) = sim
        .map
        .as_ref()
        .and_then(|map| map.bounds())
        .and_then(|bounds| bounds.index(cell))
        .map(|index| index.as_usize())
    else {
        return sim.path_cell_cost(context, cell, remaining, checks);
    };
    if let Some(value) = cache.get(index) {
        *remaining = remaining.checked_sub(1).ok_or(SearchFailure::Budget)?;
        *checks += 1;
        hits.set(hits.get() + 1);
        return Ok(value);
    }
    let value = sim.path_cell_cost(context, cell, remaining, checks)?;
    cache.insert(index, value);
    Ok(value)
}

/// Prove a zero-cost straight segment without requiring a structural graph.
pub(super) fn probe_direct(sim: &Sim, job: PathJob) -> DirectProbe {
    let map = sim.map.as_ref().expect("ground search has a map");
    let locomotor = &sim.rules.locomotors[job.locomotor];
    let profile = SearchProfile {
        surfaces: locomotor.surfaces.0,
        corner_mode: sim.rules.pathfinding.corner_mode,
        speed_by_land: &locomotor.speed_by_land,
        nav_clearance: locomotor.nav_clearance,
    };
    let context = path_cost::PathCostContext {
        mover: job.entity,
        excluded: &[],
        profile: &profile,
        nonexclusive: job.nonexclusive,
        urgency: job.urgency,
        access: sim.ground_access(job.entity),
    };
    let Some((start, target, preferred)) = direct_geometry(sim, job, context.access) else {
        return DirectProbe {
            clear: false,
            remaining: job.remaining,
            trace_work: 0,
            cost_checks: 0,
        };
    };
    let budget = std::cell::Cell::new(job.remaining);
    let checks = std::cell::Cell::new(0);
    let direct_budget = DirectBudget {
        remaining: &budget,
        checks: &checks,
    };
    let mut trace_remaining = job.remaining;
    let clear = straight::trace(start, target, &mut trace_remaining, |from, to| {
        let Some(left) = budget.get().checked_sub(1) else {
            return false;
        };
        budget.set(left);
        if !sim.path_cross_playable(
            job.entity,
            engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell: from,
            },
            engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell: to,
            },
        ) || kinematics::slope_factor(map, locomotor, from, to) != 1_i64 << 32
            || !straight::open_cross_configured(
                map,
                from,
                to,
                locomotor.surfaces.0,
                &locomotor.speed_by_land,
                (locomotor.nav_clearance, profile.corner_mode),
                |cell| {
                    direct_blocked(
                        sim,
                        job,
                        context.access,
                        preferred,
                        to,
                        cell,
                        &direct_budget,
                    )
                },
            )
        {
            return false;
        }
        let mut left = budget.get();
        let mut count = checks.get();
        let cost = sim.path_cell_cost(&context, to, &mut left, &mut count);
        budget.set(left);
        checks.set(count);
        matches!(cost, Ok(Some((0, 0))))
    });
    DirectProbe {
        clear,
        remaining: budget.get(),
        trace_work: job.remaining - trace_remaining,
        cost_checks: checks.get(),
    }
}

#[allow(clippy::too_many_arguments)]
fn smooth_flat_route(
    sim: &Sim,
    job: PathJob,
    context: &path_cost::PathCostContext<'_>,
    snapshot: Option<&crate::threat::ThreatSnapshot>,
    trail: Option<&crate::following_trail::TrailCache>,
    remaining: usize,
    cost_checks: &mut usize,
    hits: &std::cell::Cell<usize>,
    cache: &mut PathCostCache,
    route: &mut VecDeque<CellCoord>,
) -> usize {
    if !job.nonexclusive && context.access.slots != engine_schema::SubCellSlots::One {
        return 0;
    }
    let map = sim.map.as_ref().expect("ground search has a map");
    let locomotor = &sim.rules.locomotors[job.locomotor];
    let budget = std::cell::Cell::new(remaining);
    let checks = std::cell::Cell::new(*cost_checks);
    let work = smooth_path(
        map,
        job.start,
        context.profile,
        |cell| {
            if !job.nonexclusive && sim.movement.cell_occupied(cell) {
                return true;
            }
            let mut left = budget.get();
            let mut count = checks.get();
            let cost = cached_cost(sim, context, cell, &mut left, &mut count, hits, cache)
                .map(|value| threat::add(value, threat::cost(sim, snapshot, job, cell)));
            budget.set(left);
            checks.set(count);
            !matches!(cost, Ok(Some((0, 0))))
        },
        |from, to| {
            sim.path_cross_playable(
                job.entity,
                engine_map::SurfaceNode {
                    surface: engine_map::SurfaceId(0),
                    cell: from,
                },
                engine_map::SurfaceNode {
                    surface: engine_map::SurfaceId(0),
                    cell: to,
                },
            ) && kinematics::slope_factor(map, locomotor, from, to) == 1_i64 << 32
                && trail::multiplier(
                    trail,
                    engine_map::SurfaceNode {
                        surface: engine_map::SurfaceId(0),
                        cell: from,
                    },
                    engine_map::SurfaceNode {
                        surface: engine_map::SurfaceId(0),
                        cell: to,
                    },
                ) == 1
        },
        route,
    );
    *cost_checks = checks.get();
    work
}

pub(super) fn solve(
    sim: &Sim,
    task: &PathTask,
    search: &mut SearchWorkspace,
    snapshot: Option<&crate::threat::ThreatSnapshot>,
) -> PathResult {
    let job = task.job;
    if let Some(probe) = job.probe.filter(|probe| probe.clear) {
        return PathResult {
            job,
            route: super::route::Route::Flat(VecDeque::from([job.target])),
            result: Ok(()),
            direct: true,
            dynamic_blocked: false,
            static_unreachable: None,
            remaining: probe.remaining,
            ran_astar: false,
            corridor_search: false,
            corridor_fallback: false,
            detached_retries: 0,
            detached_successes: 0,
            cost_checks: probe.cost_checks,
            cache_hits: 0,
            trace_work: probe.trace_work,
            smooth_checks: 0,
            astar_pops: 0,
            link_checks: 0,
        };
    }
    let mut search_budget = job.remaining;
    let trail_cache = if job.projected.is_ok() {
        match trail::prepare(sim, job, &mut search_budget) {
            Ok(cache) => cache,
            Err(_) => return trail::budget_failure(job, search_budget),
        }
    } else {
        None
    };
    let edge_fn = |from, to, budget: &mut usize| {
        *budget = budget.checked_sub(1).ok_or(SearchFailure::Budget)?;
        if !sim.path_cross_playable(job.entity, from, to) {
            return Ok(0);
        }
        Ok(trail::multiplier(trail_cache.as_ref(), from, to))
    };
    let edge_multiplier = (trail_cache.is_some()
        || sim
            .map
            .as_ref()
            .is_some_and(|map| map.has_outside_playable_cells()))
    .then_some(&edge_fn as crate::search::EdgeMultiplier<'_>);
    let map = sim.map.as_ref().expect("ground search has a map");
    let locomotor = &sim.rules.locomotors[job.locomotor];
    let profile = SearchProfile {
        surfaces: locomotor.surfaces.0,
        corner_mode: sim.rules.pathfinding.corner_mode,
        speed_by_land: &locomotor.speed_by_land,
        nav_clearance: locomotor.nav_clearance,
    };
    if let Some(nodes) = job.surface.or_else(|| {
        task.weighted_graph.as_ref().map(|_| {
            (
                engine_map::SurfaceNode {
                    surface: engine_map::SurfaceId(0),
                    cell: job.start,
                },
                engine_map::SurfaceNode {
                    surface: engine_map::SurfaceId(0),
                    cell: job.target,
                },
                None,
            )
        })
    }) {
        let mut route = VecDeque::new();
        let mut remaining = search_budget;
        let mut checks = 0usize;
        let mut hits = 0usize;
        let mut dynamic_blocked = false;
        let mut cache = std::mem::take(&mut search.cost_cache);
        cache.begin(map.node_slots());
        let context = path_cost::PathCostContext {
            mover: job.entity,
            excluded: &[],
            profile: &profile,
            nonexclusive: job.nonexclusive,
            urgency: job.urgency,
            access: sim.ground_access(job.entity),
        };
        let mut astar_pops = 0;
        let mut link_checks = 0;
        let mut corridor_search = false;
        let mut corridor_fallback = false;
        let mut detached_retries = 0;
        let mut detached_successes = 0;
        let result = if let Err(error) = job.projected {
            Err(error)
        } else {
            let mut weight = |node: engine_map::SurfaceNode, side, budget: &mut usize| {
                if side {
                    *budget = budget.checked_sub(1).ok_or(SearchFailure::Budget)?;
                    checks += 1;
                    let open =
                        job.nonexclusive || !sim.movement.cell_snapshot_node(node).is_occupied();
                    return Ok(open.then_some((0, 0)));
                }
                let index = map
                    .node_index(node)
                    .expect("search nodes are map indexed")
                    .as_usize();
                let value = if let Some(value) = cache.get(index) {
                    *budget = budget.checked_sub(1).ok_or(SearchFailure::Budget)?;
                    checks += 1;
                    hits += 1;
                    value
                } else {
                    let value = sim.path_cell_cost_node(&context, node, budget, &mut checks)?;
                    cache.insert(index, value);
                    value
                };
                dynamic_blocked |= value.is_none();
                Ok(threat::add(
                    value,
                    threat::cost(sim, snapshot, job, node.cell),
                ))
            };
            if let Some(graph) = &task.weighted_graph {
                let outcome = corridor::search_surface(
                    sim,
                    job,
                    graph,
                    &mut search.surface,
                    nodes,
                    &profile,
                    snapshot,
                    edge_multiplier,
                    &mut weight,
                    &mut remaining,
                    &mut route,
                );
                astar_pops = outcome.pops;
                link_checks = outcome.links;
                corridor_search = outcome.used;
                corridor_fallback = outcome.fallback;
                detached_retries = usize::from(outcome.detached);
                detached_successes = usize::from(outcome.detached_success);
                outcome.result
            } else {
                let result = search.surface.find_surface_path_with_edges(
                    map,
                    (
                        nodes,
                        locomotor.mode == Some(engine_schema::LocomotorMode::Teleport),
                    ),
                    (&profile, &sim.rules.pathfinding),
                    (
                        |node| sim.surface_enabled(node),
                        &mut weight,
                        edge_multiplier,
                    ),
                    &mut remaining,
                    &mut route,
                );
                astar_pops = search.surface.pops();
                link_checks = search.surface.link_checks();
                result
            }
        };
        let mut static_unreachable = None;
        if job.diagnose_static && result == Err(SearchFailure::NoPath) {
            let static_result = static_surface_reachable(
                sim,
                search,
                job.entity,
                nodes,
                &profile,
                (&mut remaining, &mut checks, &mut route),
            );
            astar_pops += search.surface.pops();
            link_checks += search.surface.link_checks();
            static_unreachable = match static_result {
                Ok(reachable) => Some(!reachable),
                Err(SearchFailure::Budget | SearchFailure::NoPath) => None,
            };
        }
        if result.is_err() {
            route.clear();
        }
        let flat = result.is_ok()
            && nodes.0.surface.0 == 0
            && route
                .iter()
                .all(|step| step.node.surface.0 == 0 && !step.via_link);
        let mut smooth_checks = 0;
        let route = if flat {
            let mut cells = route.into_iter().map(|step| step.node.cell).collect();
            let cache_hits = std::cell::Cell::new(hits);
            smooth_checks = smooth_flat_route(
                sim,
                job,
                &context,
                snapshot,
                trail_cache.as_ref(),
                remaining,
                &mut checks,
                &cache_hits,
                &mut cache,
                &mut cells,
            );
            hits = cache_hits.get();
            super::route::Route::Flat(cells)
        } else {
            super::route::Route::Surface(route)
        };
        search.cost_cache = cache;
        return PathResult {
            job,
            route,
            result,
            direct: false,
            dynamic_blocked,
            static_unreachable,
            remaining,
            ran_astar: true,
            corridor_search,
            corridor_fallback,
            detached_retries,
            detached_successes,
            cost_checks: checks,
            cache_hits: hits,
            trace_work: 0,
            smooth_checks,
            astar_pops,
            link_checks,
        };
    }
    let context = path_cost::PathCostContext {
        mover: job.entity,
        excluded: &[],
        profile: &profile,
        nonexclusive: job.nonexclusive,
        urgency: job.urgency,
        access: sim.ground_access(job.entity),
    };
    let mut route = VecDeque::new();
    let mut remaining = search_budget;
    let mut cache = std::mem::take(&mut search.cost_cache);
    cache.begin(map.bounds().map_or(0, |bounds| bounds.len()));
    let hits = std::cell::Cell::new(0);
    let mut cost_checks = job.probe.map_or(0, |probe| probe.cost_checks);
    let dynamic_blocked = std::cell::Cell::new(job.dynamic_unreachable);
    let budget = std::cell::Cell::new(remaining);
    let checks = std::cell::Cell::new(0);
    let direct_budget = DirectBudget {
        remaining: &budget,
        checks: &checks,
    };
    let mut trace_remaining = remaining;
    let geometry = direct_geometry(sim, job, context.access);
    let direct = job.direct
        && geometry.is_some_and(|(start, target, preferred)| {
            straight::trace(start, target, &mut trace_remaining, |from, to| {
                let Some(left) = budget.get().checked_sub(1) else {
                    return false;
                };
                budget.set(left);
                if !sim.path_cross_playable(
                    job.entity,
                    engine_map::SurfaceNode {
                        surface: engine_map::SurfaceId(0),
                        cell: from,
                    },
                    engine_map::SurfaceNode {
                        surface: engine_map::SurfaceId(0),
                        cell: to,
                    },
                ) || trail::multiplier(
                    trail_cache.as_ref(),
                    engine_map::SurfaceNode {
                        surface: engine_map::SurfaceId(0),
                        cell: from,
                    },
                    engine_map::SurfaceNode {
                        surface: engine_map::SurfaceId(0),
                        cell: to,
                    },
                ) > 1
                    || kinematics::slope_factor(map, locomotor, from, to) != 1_i64 << 32
                    || !straight::open_cross_configured(
                        map,
                        from,
                        to,
                        profile.surfaces,
                        profile.speed_by_land,
                        (profile.nav_clearance, profile.corner_mode),
                        |cell| {
                            direct_blocked(
                                sim,
                                job,
                                context.access,
                                preferred,
                                to,
                                cell,
                                &direct_budget,
                            )
                        },
                    )
                {
                    return false;
                }
                let mut left = budget.get();
                let mut count = checks.get();
                let cost = cached_cost(sim, &context, to, &mut left, &mut count, &hits, &mut cache)
                    .map(|value| threat::add(value, threat::cost(sim, snapshot, job, to)));
                budget.set(left);
                checks.set(count);
                matches!(cost, Ok(Some((0, 0))))
            })
        });
    let trace_work = remaining - trace_remaining + job.probe.map_or(0, |probe| probe.trace_work);
    cost_checks += checks.get();
    remaining = budget.get();
    let ran_astar = job.projected.is_ok() && !direct;
    let astar_budget = remaining;
    let astar_cost_checks = cost_checks;
    let mut corridor_search = false;
    let mut corridor_fallback = false;
    let result = if direct {
        route.push_back(job.target);
        Ok(())
    } else if job.projected.is_ok() {
        let checks = std::cell::Cell::new(cost_checks);
        let mut weight = |cell, side, budget: &mut usize| {
            if side {
                *budget = budget.checked_sub(1).ok_or(SearchFailure::Budget)?;
                checks.set(checks.get() + 1);
                let blocked = !job.nonexclusive && sim.movement.cell_occupied(cell);
                if blocked {
                    dynamic_blocked.set(true);
                }
                return Ok((!blocked).then_some((0, 0)));
            }
            let mut count = checks.get();
            let cost = cached_cost(sim, &context, cell, budget, &mut count, &hits, &mut cache)
                .map(|value| threat::add(value, threat::cost(sim, snapshot, job, cell)));
            checks.set(count);
            if matches!(cost, Ok(None)) {
                dynamic_blocked.set(true);
            }
            cost
        };
        // After real congestion, search globally so a locally valid coarse
        // corridor cannot repeatedly trap the order behind an immovable ally.
        let result = if let Some(corridor) = &task.corridor
            && job.urgency == 0
            && sim.movement_threat_avoidance(job.entity) == 0
        {
            corridor_search = true;
            let allowance = remaining / 2;
            let mut corridor_remaining = allowance;
            let result = search.find_weighted_path_with_edges(
                map,
                (job.start, job.target, Some(corridor)),
                (&profile, &sim.rules.pathfinding),
                (&mut weight, edge_multiplier),
                &mut corridor_remaining,
                &mut route,
            );
            remaining -= allowance - corridor_remaining;
            if result.is_ok() {
                result
            } else {
                corridor_fallback = true;
                search.find_weighted_path_with_edges(
                    map,
                    (job.start, job.target, None),
                    (&profile, &sim.rules.pathfinding),
                    (&mut weight, edge_multiplier),
                    &mut remaining,
                    &mut route,
                )
            }
        } else {
            search.find_weighted_path_with_edges(
                map,
                (job.start, job.target, None),
                (&profile, &sim.rules.pathfinding),
                (&mut weight, edge_multiplier),
                &mut remaining,
                &mut route,
            )
        };
        cost_checks = checks.get();
        result
    } else {
        job.projected.map(|_| ())
    };
    if result.is_err() {
        route.clear();
    }
    let astar_pops = (astar_budget - remaining).saturating_sub(cost_checks - astar_cost_checks);
    let smooth_checks = if result.is_ok() && !direct {
        smooth_flat_route(
            sim,
            job,
            &context,
            snapshot,
            trail_cache.as_ref(),
            remaining,
            &mut cost_checks,
            &hits,
            &mut cache,
            &mut route,
        )
    } else {
        0
    };
    search.cost_cache = cache;
    PathResult {
        job,
        route: super::route::Route::Flat(route),
        result,
        direct,
        dynamic_blocked: dynamic_blocked.get(),
        static_unreachable: None,
        remaining,
        ran_astar,
        corridor_search,
        corridor_fallback,
        detached_retries: 0,
        detached_successes: 0,
        cost_checks,
        cache_hits: hits.get(),
        trace_work,
        smooth_checks,
        astar_pops,
        link_checks: 0,
    }
}

mod commit;
mod corridor;
mod static_surface;
pub(super) use static_surface::static_surface_reachable;
mod threat;
mod trail;
