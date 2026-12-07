// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// Finish one immutable-view batch and publish results in stable slot order.
    pub(in crate::motion::movement) fn flush_path_jobs(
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

    pub(in crate::motion::movement) fn commit_path_result(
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
        unit.path.set_flat(route);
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
            Err(SearchFailure::Budget) if unit.retries < u16::from(RETRY_LIMIT - 1) => {
                unit.retries = unit.retries.saturating_add(1).min(u16::from(RETRY_LIMIT));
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
                let request = (
                    self.frame
                        .saturating_add(u64::from(self.rules.pathfinding.path_delay)),
                    entity,
                );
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
                    unit.guard_retry_at = Some(
                        self.frame
                            .saturating_add(u64::from(self.rules.pathfinding.path_delay)),
                    );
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
                && let Some(cell) = super::super::frame::claimed_destination(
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
