// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Serial preparation of immutable, request-local weighted component graphs.
use super::*;
use engine_map::{SurfaceId, SurfaceNode};

pub(super) fn prepare_graphs(sim: &mut Sim, tasks: &mut [PathTask]) {
    if !sim.rules.pathfinding.corridor_retry
        && !tasks
            .iter()
            .any(|task| sim.movement_threat_avoidance(task.job.entity) != 0)
    {
        return;
    }
    let Some(map) = sim.map.as_ref().cloned() else {
        return;
    };
    let mut zones = std::mem::take(&mut sim.movement.zones);
    for task in tasks {
        let job = task.job;
        if job.projected.is_err()
            || job.probe.is_some_and(|probe| probe.clear)
            || (sim.movement_threat_avoidance(job.entity) == 0
                && !sim.rules.pathfinding.corridor_retry)
            || sim.rules.locomotors[job.locomotor].mode
                == Some(engine_schema::LocomotorMode::Teleport)
        {
            continue;
        }
        let (start, target) = job.surface.map_or_else(
            || {
                (
                    SurfaceNode {
                        surface: SurfaceId(0),
                        cell: job.start,
                    },
                    SurfaceNode {
                        surface: SurfaceId(0),
                        cell: job.target,
                    },
                )
            },
            |(start, target, _)| (start, target),
        );
        let locomotor = &sim.rules.locomotors[job.locomotor];
        let speed = locomotor.speed_by_land;
        let profile = SearchProfile {
            surfaces: locomotor.surfaces.0,
            corner_mode: sim.rules.pathfinding.corner_mode,
            speed_by_land: &speed,
            nav_clearance: locomotor.nav_clearance,
        };
        // Like the existing coarse precheck, reserve the rest of the request
        // budget for worker search. Failure is unknown, not disconnection.
        let allowance = task.job.remaining / 4;
        let mut remaining = allowance;
        let mut built = 0;
        let graph = zones.freeze_weighted_surface_graph(
            &map,
            (start, target),
            &profile,
            |node| {
                sim.surface_enabled(node)
                    && (node == start
                        || !map.has_outside_playable_cells()
                        || sim.path_cell_playable(job.entity, node))
            },
            &mut remaining,
            &mut built,
        );
        task.job.remaining -= allowance - remaining;
        sim.movement.work.corridor_checks += allowance - remaining;
        sim.movement.work.zone_build_cells += built * 64;
        if let Ok(Some(graph)) = graph {
            task.weighted_graph = Some(graph);
        }
    }
    sim.movement.zones = zones;
}

pub(super) struct RouteOutcome {
    pub result: Result<(), SearchFailure>,
    pub pops: usize,
    pub links: usize,
    pub used: bool,
    pub fallback: bool,
    pub detached: bool,
    pub detached_success: bool,
}

/// The frozen graph is immutable here. Each route and detached edge is private
/// to this worker request, and all attempts draw from the same budget.
#[allow(clippy::too_many_arguments)]
pub(super) fn search_surface(
    sim: &Sim,
    job: PathJob,
    graph: &crate::search::FrozenSurfaceGraph,
    search: &mut crate::search::SurfaceSearchWorkspace,
    nodes: (SurfaceNode, SurfaceNode, Option<u8>),
    profile: &SearchProfile<'_>,
    snapshot: Option<&crate::threat::ThreatSnapshot>,
    edge_multiplier: Option<crate::search::EdgeMultiplier<'_>>,
    weight: &mut impl FnMut(SurfaceNode, bool, &mut usize) -> Result<Option<(u64, u64)>, SearchFailure>,
    remaining: &mut usize,
    route: &mut VecDeque<crate::search::SurfacePathStep>,
) -> RouteOutcome {
    let map = sim.map.as_ref().expect("surface path map");
    let config = &sim.rules.pathfinding;
    let teleport =
        sim.rules.locomotors[job.locomotor].mode == Some(engine_schema::LocomotorMode::Teleport);
    let threat = |node: SurfaceNode| threat::units(sim, snapshot, job, node.cell);
    let mut pops = 0;
    let mut links = 0;
    let mut used = false;
    let mut fallback = false;
    let mut detached = false;
    let mut detached_success = false;
    let candidate = graph
        .weighted_route(config.orthogonal_step_cost, threat, None, remaining)
        .ok()
        .flatten();
    if let Some(candidate) = candidate {
        used = true;
        let failed = std::cell::Cell::new(None);
        let on_blocked = |from, to, budget: &mut usize| {
            if failed.get().is_none()
                && let Some(edge) = graph.blocked_edge(from, to, budget)?
            {
                for pair in candidate.components.windows(2) {
                    *budget = budget.checked_sub(1).ok_or(SearchFailure::Budget)?;
                    if (pair[0], pair[1]) == edge {
                        failed.set(Some(edge));
                        break;
                    }
                }
            }
            Ok(())
        };
        let allowance = *remaining / 2;
        let mut local = allowance;
        let result = search.find_surface_path_with_hooks(
            map,
            (nodes, teleport),
            (profile, config),
            (
                |node| sim.surface_enabled(node) && candidate.contains(node),
                &mut *weight,
                edge_multiplier,
                Some(&on_blocked),
            ),
            &mut local,
            route,
        );
        *remaining -= allowance - local;
        pops += search.pops();
        links += search.link_checks();
        if result.is_ok() {
            return RouteOutcome {
                result,
                pops,
                links,
                used,
                fallback,
                detached,
                detached_success,
            };
        }
        fallback = true;
        if config.corridor_retry
            && let Some(edge) = failed.get()
            && let Ok(Some(candidate)) =
                graph.weighted_route(config.orthogonal_step_cost, threat, Some(edge), remaining)
        {
            detached = true;
            let allowance = *remaining / 2;
            let mut local = allowance;
            let result = search.find_surface_path_with_hooks(
                map,
                (nodes, teleport),
                (profile, config),
                (
                    |node| sim.surface_enabled(node) && candidate.contains(node),
                    &mut *weight,
                    edge_multiplier,
                    None,
                ),
                &mut local,
                route,
            );
            *remaining -= allowance - local;
            pops += search.pops();
            links += search.link_checks();
            if result.is_ok() {
                detached_success = true;
                return RouteOutcome {
                    result,
                    pops,
                    links,
                    used,
                    fallback,
                    detached,
                    detached_success,
                };
            }
        }
    }
    let result = search.find_surface_path_with_edges(
        map,
        (nodes, teleport),
        (profile, config),
        (|node| sim.surface_enabled(node), weight, edge_multiplier),
        remaining,
        route,
    );
    pops += search.pops();
    links += search.link_checks();
    RouteOutcome {
        result,
        pops,
        links,
        used,
        fallback,
        detached,
        detached_success,
    }
}
