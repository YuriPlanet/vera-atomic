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
}

pub(super) struct PathResult {
    pub job: PathJob,
    pub route: VecDeque<CellCoord>,
    pub result: Result<(), SearchFailure>,
    pub direct: bool,
    pub dynamic_blocked: bool,
    pub ran_astar: bool,
    pub corridor_search: bool,
    pub corridor_fallback: bool,
    pub cost_checks: usize,
    pub cache_hits: usize,
    pub trace_work: usize,
    pub smooth_checks: usize,
    pub astar_pops: usize,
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
        speed_by_land: &locomotor.speed_by_land,
    };
    let context = path_cost::PathCostContext {
        mover: job.entity,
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
        if kinematics::slope_factor(map, locomotor, from, to) != 1_i64 << 32
            || !straight::open_cross(
                map,
                from,
                to,
                locomotor.surfaces.0,
                &locomotor.speed_by_land,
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

pub(super) fn solve(sim: &Sim, task: &PathTask, search: &mut SearchWorkspace) -> PathResult {
    let job = task.job;
    if let Some(probe) = job.probe.filter(|probe| probe.clear) {
        return PathResult {
            job,
            route: VecDeque::from([job.target]),
            result: Ok(()),
            direct: true,
            dynamic_blocked: false,
            ran_astar: false,
            corridor_search: false,
            corridor_fallback: false,
            cost_checks: probe.cost_checks,
            cache_hits: 0,
            trace_work: probe.trace_work,
            smooth_checks: 0,
            astar_pops: 0,
        };
    }
    let map = sim.map.as_ref().expect("ground search has a map");
    let locomotor = &sim.rules.locomotors[job.locomotor];
    let profile = SearchProfile {
        surfaces: locomotor.surfaces.0,
        speed_by_land: &locomotor.speed_by_land,
    };
    let context = path_cost::PathCostContext {
        mover: job.entity,
        profile: &profile,
        nonexclusive: job.nonexclusive,
        urgency: job.urgency,
        access: sim.ground_access(job.entity),
    };
    let mut route = VecDeque::new();
    let mut remaining = job.remaining;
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
                if kinematics::slope_factor(map, locomotor, from, to) != 1_i64 << 32
                    || !straight::open_cross(
                        map,
                        from,
                        to,
                        profile.surfaces,
                        profile.speed_by_land,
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
                let cost = cached_cost(sim, &context, to, &mut left, &mut count, &hits, &mut cache);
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
            let cost = cached_cost(sim, &context, cell, budget, &mut count, &hits, &mut cache);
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
        {
            corridor_search = true;
            let allowance = remaining / 2;
            let mut corridor_remaining = allowance;
            let result = search.find_weighted_path_in(
                map,
                (job.start, job.target, Some(corridor)),
                &profile,
                &mut weight,
                &mut corridor_remaining,
                &mut route,
            );
            remaining -= allowance - corridor_remaining;
            if result.is_ok() {
                result
            } else {
                corridor_fallback = true;
                search.find_weighted_path_in(
                    map,
                    (job.start, job.target, None),
                    &profile,
                    &mut weight,
                    &mut remaining,
                    &mut route,
                )
            }
        } else {
            search.find_weighted_path_in(
                map,
                (job.start, job.target, None),
                &profile,
                &mut weight,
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
    let mut smooth_checks = 0;
    if result.is_ok()
        && !direct
        && (job.nonexclusive || context.access.slots == engine_schema::SubCellSlots::One)
    {
        let budget = std::cell::Cell::new(remaining);
        let checks = std::cell::Cell::new(cost_checks);
        smooth_checks = smooth_path(
            map,
            job.start,
            &profile,
            |cell| {
                if !job.nonexclusive && sim.movement.cell_occupied(cell) {
                    return true;
                }
                let mut left = budget.get();
                let mut count = checks.get();
                let cost = cached_cost(
                    sim, &context, cell, &mut left, &mut count, &hits, &mut cache,
                );
                budget.set(left);
                checks.set(count);
                !matches!(cost, Ok(Some((0, 0))))
            },
            |from, to| kinematics::slope_factor(map, locomotor, from, to) == 1_i64 << 32,
            &mut route,
        );
        cost_checks = checks.get();
    }
    search.cost_cache = cache;
    PathResult {
        job,
        route,
        result,
        direct,
        dynamic_blocked: dynamic_blocked.get(),
        ran_astar,
        corridor_search,
        corridor_fallback,
        cost_checks,
        cache_hits: hits.get(),
        trace_work,
        smooth_checks,
        astar_pops,
    }
}

impl Sim {
    /// Finish one immutable-view batch and publish results in stable slot order.
    pub(super) fn flush_path_jobs(
        &mut self,
        jobs: &mut Vec<PathTask>,
        claims: &mut Option<Vec<(HouseId, CellCoord, u32)>>,
        deferred: &mut Vec<(u64, SlotHandle)>,
    ) {
        if jobs.is_empty() {
            return;
        }
        self.movement.work.search_batch_peak = self.movement.work.search_batch_peak.max(jobs.len());
        let configured = match self.movement.search_worker_count {
            0 => 4,
            count => count,
        };
        let count = configured.min(jobs.len());
        let mut scratch = std::mem::take(&mut self.movement.search_workers);
        if scratch.len() < count {
            scratch.resize_with(count, SearchWorkspace::default);
        }
        let mut results: [Option<PathResult>; PATHS_PER_FRAME] = std::array::from_fn(|_| None);
        let results = &mut results[..jobs.len()];
        let chunk = jobs.len().div_ceil(count);
        if count == 1 {
            for (job, result) in jobs.iter().zip(results.iter_mut()) {
                *result = Some(solve(self, job, &mut scratch[0]));
            }
        } else {
            self.movement.work.search_parallel_batches += 1;
            let view: &Sim = self;
            std::thread::scope(|scope| {
                for ((job_chunk, result_chunk), worker) in jobs
                    .chunks(chunk)
                    .zip(results.chunks_mut(chunk))
                    .zip(scratch.iter_mut())
                {
                    scope.spawn(move || {
                        for (job, result) in job_chunk.iter().zip(result_chunk) {
                            *result = Some(solve(view, job, worker));
                        }
                    });
                }
            });
        }
        self.movement.search_workers = scratch;
        results.sort_unstable_by_key(|result| result.as_ref().expect("job completed").job.entity);
        for result in results {
            self.commit_path_result(result.take().expect("job completed"), claims, deferred);
        }
        jobs.clear();
    }

    pub(super) fn commit_path_result(
        &mut self,
        outcome: path_search::PathResult,
        claims: &mut Option<Vec<(HouseId, CellCoord, u32)>>,
        deferred: &mut Vec<(u64, SlotHandle)>,
    ) {
        let path_search::PathResult {
            job,
            route,
            result: path,
            direct,
            dynamic_blocked,
            ran_astar,
            corridor_search,
            corridor_fallback,
            cost_checks,
            cache_hits,
            trace_work,
            smooth_checks,
            astar_pops,
        } = outcome;
        let path_search::PathJob {
            entity,
            house,
            start,
            requested,
            target,
            old_claim,
            nonexclusive,
            urgency,
            ..
        } = job;
        self.movement.work.searches_by_urgency[urgency] += usize::from(ran_astar);
        self.movement.work.corridor_searches += usize::from(corridor_search);
        self.movement.work.corridor_fallbacks += usize::from(corridor_fallback);
        self.movement.work.path_cost_checks += cost_checks;
        self.movement.work.path_cost_cache_hits += cache_hits;
        self.movement.work.straight_checks += trace_work;
        self.movement.work.smooth_checks += smooth_checks;
        self.movement.work.search_pops += astar_pops;
        let unit = self.movement.units.get_mut(entity.slot).unwrap();
        unit.request = None;
        unit.path = route;
        unit.straight = direct
            || unit.path.front().is_some_and(|next| {
                (i64::from(next.x) - i64::from(start.x)).abs() > 1
                    || (i64::from(next.y) - i64::from(start.y)).abs() > 1
            });
        match path {
            Ok(()) => {
                unit.projected_goal = (target != requested).then_some(ProjectedGoal {
                    requested,
                    effective: target,
                });
            }
            Err(SearchFailure::Budget) if unit.retries < RETRY_LIMIT - 1 => {
                unit.retries = unit.retries.saturating_add(1).min(RETRY_LIMIT);
                let delay = 1_u64 << unit.retries.min(3);
                let request = (self.frame.saturating_add(delay), entity);
                unit.request = Some(request);
                deferred.push(request);
                self.movement.diagnostics.push(MovementDiagnostic {
                    frame: self.frame,
                    entity: self.registry.id(entity),
                    kind: MovementDiagnosticKind::SearchBudget,
                });
            }
            Err(SearchFailure::NoPath)
                if dynamic_blocked
                    && unit.replans
                        < self.rules.pathfinding.replan_urgency_steps[2].max(RETRY_LIMIT) =>
            {
                unit.replans = unit.replans.saturating_add(1);
                let request = (self.frame.saturating_add(u64::from(RETRY_LIMIT)), entity);
                unit.request = Some(request);
                deferred.push(request);
                self.movement.diagnostics.push(MovementDiagnostic {
                    frame: self.frame,
                    entity: self.registry.id(entity),
                    kind: MovementDiagnosticKind::Congested,
                });
            }
            Err(error) => {
                let persistent = unit.force_movement
                    || unit
                        .orders
                        .front()
                        .is_some_and(|order| order.kind == OrderKind::Guard);
                if persistent {
                    unit.guard_retry_at = Some(self.frame.saturating_add(u64::from(RETRY_LIMIT)));
                    if unit.chase_destination.is_some() {
                        unit.chase_attempt = unit.chase_attempt.wrapping_add(1);
                    }
                } else {
                    unit.orders.pop_front();
                    unit.projected_goal = None;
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
        if let Some(claims) = claims {
            if let Some(cell) = old_claim
                && let Ok(index) = claims.binary_search(&(house, cell, entity.slot))
            {
                claims.remove(index);
            }
            if !nonexclusive
                && self.movement.active.contains(entity.slot as usize)
                && let Some(cell) = super::frame::claimed_destination(
                    unit,
                    self.entities.positions[entity.slot as usize],
                )
            {
                let claim = (house, cell, entity.slot);
                let index = claims.binary_search(&claim).unwrap_or_else(|index| index);
                claims.insert(index, claim);
            }
        }
    }
}
