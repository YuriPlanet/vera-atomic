// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded fallback for expensive congestion detours on flat ground.
use super::*;

pub(in crate::motion::movement) fn solve(
    sim: &Sim,
    task: &PathTask,
    search: &mut SearchWorkspace,
    snapshot: Option<&crate::threat::ThreatSnapshot>,
) -> PathResult {
    let job = task.job;
    if sim.rules.pathfinding.search_closure != engine_schema::SearchClosure::WriteOnce
        || job.urgency != 2
        || job.projected.is_err()
        || job.direct
        || job.probe.is_some()
        || job.surface.is_some()
        || task.weighted_graph.is_some()
        || job.nonexclusive
        || sim.rules.locomotors[job.locomotor].mode != Some(engine_schema::LocomotorMode::Ground)
        || sim.rules.pathfinding.route_around_ally_cost <= sim.rules.pathfinding.jammed_ally_cost
        || matches!(sim.rules.pathfinding.route_around_search_budget, 0 | 100)
    {
        return solve_with_budget(sim, task, search, snapshot, job, None);
    }

    // Reserve fallback work only when the search actually encounters a higher
    // allied occupancy cost. A found route or a no-path proof keeps its result.
    let reserve = std::cell::Cell::new(0);
    let first = solve_with_budget(sim, task, search, snapshot, job, Some(&reserve));
    if first.result != Err(SearchFailure::Budget) || reserve.get() == 0 {
        return first;
    }

    let mut fallback = job;
    fallback.urgency = 1;
    fallback.remaining = reserve.get() + first.remaining;
    let mut result = solve_with_budget(sim, task, search, snapshot, fallback, None);
    result.job = job;
    result.ran_astar |= first.ran_astar;
    result.dynamic_blocked |= first.dynamic_blocked;
    result.corridor_search |= first.corridor_search;
    result.corridor_fallback |= first.corridor_fallback;
    result.detached_retries += first.detached_retries;
    result.detached_successes += first.detached_successes;
    result.cost_checks += first.cost_checks;
    result.cache_hits += first.cache_hits;
    result.trace_work += first.trace_work;
    result.smooth_checks += first.smooth_checks;
    result.astar_pops += first.astar_pops;
    result.link_checks += first.link_checks;
    result
}
