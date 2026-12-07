// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Request-local directed trail sampling from a frozen movement view.
use super::*;
use crate::following_trail::{TrailBuilder, TrailCache};
use engine_map::{SurfaceId, SurfaceNode};

pub(super) fn prepare(
    sim: &Sim,
    job: PathJob,
    remaining: &mut usize,
) -> Result<Option<TrailCache>, SearchFailure> {
    let multiplier = sim.rules.pathfinding.following_trail_multiplier;
    let hops = sim.rules.pathfinding.jam_lookahead_hops;
    if multiplier <= 1 || hops == 0 {
        return Ok(None);
    }
    let start = job.surface.map_or(
        SurfaceNode {
            surface: SurfaceId(0),
            cell: job.start,
        },
        |nodes| nodes.0,
    );
    let dx = i64::from(job.target.x) - i64::from(job.start.x);
    let dy = i64::from(job.target.y) - i64::from(job.start.y);
    let mut candidates = Vec::new();
    for oy in -1_i32..=1 {
        for ox in -1_i32..=1 {
            *remaining = remaining.checked_sub(1).ok_or(SearchFailure::Budget)?;
            let (Some(x), Some(y)) = (job.start.x.checked_add(ox), job.start.y.checked_add(oy))
            else {
                continue;
            };
            let node = SurfaceNode {
                cell: CellCoord { x, y },
                ..start
            };
            for other in sim.movement.occupants_node(node).into_iter().flatten() {
                *remaining = remaining.checked_sub(1).ok_or(SearchFailure::Budget)?;
                if other == job.entity || !sim.is_alive_slot(other) {
                    continue;
                }
                let owner = sim.entities.owners[other.slot as usize];
                if sim.house_setup[owner.0 as usize].alliance
                    != sim.house_setup[job.house.0 as usize].alliance
                {
                    continue;
                }
                let position = sim.entities.positions[other.slot as usize].cell_floor();
                let forward = (i64::from(position.x) - i64::from(start.cell.x)) * dx
                    + (i64::from(position.y) - i64::from(start.cell.y)) * dy;
                if forward <= 0 {
                    continue;
                }
                if sim
                    .movement
                    .units
                    .get(other.slot)
                    .is_some_and(|unit| !unit.path.is_empty())
                {
                    candidates.push(other);
                }
            }
        }
    }
    candidates.sort_unstable();
    candidates.dedup();
    if candidates.is_empty() {
        return Ok(None);
    }
    let mut builder = TrailBuilder::new(multiplier, hops).expect("enabled multiplier");
    for actor in candidates {
        let unit = sim
            .movement
            .units
            .get(actor.slot)
            .expect("selected moving actor");
        let waypoints = unit
            .path
            .steps()
            .take_while(|step| !step.via_link && step.node.surface == start.surface)
            .map(|step| step.node.cell);
        builder
            .add_path_on_surface(
                start.surface.0,
                sim.entities.positions[actor.slot as usize],
                waypoints,
                remaining,
            )
            .map_err(|_| SearchFailure::Budget)?;
    }
    Ok(Some(builder.finish()))
}

pub(super) fn multiplier(cache: Option<&TrailCache>, from: SurfaceNode, to: SurfaceNode) -> u32 {
    if from.surface != to.surface {
        return 1;
    }
    cache
        .and_then(|cache| cache.multiplier_on_surface(from.surface.0, from.cell, to.cell))
        .unwrap_or(1)
}

pub(super) fn budget_failure(job: PathJob, remaining: usize) -> PathResult {
    PathResult {
        job,
        route: super::super::route::Route::default(),
        result: Err(SearchFailure::Budget),
        direct: false,
        dynamic_blocked: false,
        static_unreachable: None,
        remaining,
        ran_astar: false,
        corridor_search: false,
        corridor_fallback: false,
        detached_retries: 0,
        detached_successes: 0,
        cost_checks: 0,
        cache_hits: 0,
        trace_work: 0,
        smooth_checks: 0,
        astar_pops: 0,
        link_checks: 0,
    }
}
