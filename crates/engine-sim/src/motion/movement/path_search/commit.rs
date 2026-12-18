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
        threat_snapshot: &mut Option<crate::threat::ThreatSnapshot>,
    ) {
        if jobs.is_empty() {
            return;
        }
        self.movement.work.search_batches += 1;
        if threat_snapshot.is_none() {
            *threat_snapshot = threat::for_batch(self, jobs);
            if threat_snapshot.is_some() {
                self.movement.work.threat_snapshot_builds += 1;
            }
        }
        horizon::prepare(self, jobs);
        corridor::prepare_graphs(self, jobs);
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
                *result = Some(solve(self, job, &mut scratch[0], threat_snapshot.as_ref()));
            }
        } else {
            self.movement.work.search_parallel_batches += 1;
            let view: &Sim = self;
            let snapshot = threat_snapshot.as_ref();
            std::thread::scope(|scope| {
                for ((job_chunk, result_chunk), worker) in jobs
                    .chunks(chunk)
                    .zip(results.chunks_mut(chunk))
                    .zip(scratch.iter_mut())
                {
                    scope.spawn(move || {
                        for (job, result) in job_chunk.iter().zip(result_chunk) {
                            *result = Some(solve(view, job, worker, snapshot));
                        }
                    });
                }
            });
        }
        self.movement.search_workers = scratch;
        results.sort_unstable_by_key(|result| result.as_ref().expect("job completed").job.entity);
        for result in results {
            let outcome = self.retry_surface_projection(
                result.take().expect("job completed"),
                threat_snapshot.as_ref(),
            );
            self.commit_path_result(outcome, claims, deferred);
        }
        jobs.clear();
    }

    /// Projection is resolved after prior slots commit so that lease claims are current.
    /// Each fallback is solved on an immutable worker with the same remaining budget.
    fn retry_surface_projection(
        &mut self,
        mut outcome: PathResult,
        snapshot: Option<&crate::threat::ThreatSnapshot>,
    ) -> PathResult {
        let Some((start, requested_node, heading)) = outcome.job.surface else {
            return outcome;
        };
        if !outcome.job.diagnose_static || outcome.result != Err(SearchFailure::NoPath) {
            return outcome;
        }
        let mut tried = Vec::new();
        let mut claims = None;
        loop {
            match outcome.static_unreachable {
                Some(true) => {}
                Some(false) => return outcome,
                None => {
                    outcome.result = Err(SearchFailure::Budget);
                    return outcome;
                }
            }
            if !outcome.job.nonexclusive && claims.is_none() {
                let count = self.movement.units.slots.len();
                let Some(left) = outcome.remaining.checked_sub(count) else {
                    outcome.result = Err(SearchFailure::Budget);
                    outcome.remaining = 0;
                    return outcome;
                };
                outcome.remaining = left;
                claims = Some(super::super::frame::initial_claims(self));
            }
            let previous = outcome.job.target;
            let index = tried.binary_search(&previous).unwrap_or_else(|index| index);
            tried.insert(index, previous);
            let map = self.map.as_ref().expect("surface path map").clone();
            let locomotor = &self.rules.locomotors[outcome.job.locomotor];
            let speeds = locomotor.speed_by_land;
            let profile = SearchProfile {
                surfaces: locomotor.surfaces.0,
                corner_mode: self.rules.pathfinding.corner_mode,
                speed_by_land: &speeds,
                nav_clearance: locomotor.nav_clearance,
            };
            let request = engine_map::SurfaceNode {
                cell: outcome.job.requested,
                ..requested_node
            };
            let (candidate, remaining) = self.surface_target_with_policy(
                &map,
                outcome.job.entity,
                (start, request),
                &profile,
                outcome.job.nonexclusive,
                outcome.job.urgency,
                outcome.remaining,
                &tried,
                true,
                claims.as_deref(),
            );
            let target = match candidate {
                Ok(cell) => cell,
                Err(error) => {
                    outcome.result = Err(error);
                    outcome.remaining = remaining;
                    return outcome;
                }
            };
            let mut job = outcome.job;
            job.target = target;
            job.projected = Ok(target);
            job.remaining = remaining;
            job.surface = Some((
                start,
                engine_map::SurfaceNode {
                    cell: target,
                    ..requested_node
                },
                heading,
            ));
            let task = PathTask {
                job,
                corridor: None,
                weighted_graph: None,
            };
            let mut scratch = self.movement.search_workers.pop().unwrap_or_default();
            let mut next = std::thread::scope(|scope| {
                let view: &Sim = self;
                scope
                    .spawn(|| solve(view, &task, &mut scratch, snapshot))
                    .join()
                    .expect("surface fallback worker")
            });
            self.movement.search_workers.push(scratch);
            // Projection changes the destination, not the work already done.
            // Keep the rejected leg marked for removal at commit.
            next.corridor_search |= outcome.corridor_search;
            next.corridor_fallback |= outcome.corridor_fallback;
            next.cost_checks += outcome.cost_checks;
            next.cache_hits += outcome.cache_hits;
            next.trace_work += outcome.trace_work;
            next.smooth_checks += outcome.smooth_checks;
            next.astar_pops += outcome.astar_pops;
            next.link_checks += outcome.link_checks;
            next.detached_retries += outcome.detached_retries;
            next.detached_successes += outcome.detached_successes;
            outcome = next;
            if outcome.result != Err(SearchFailure::NoPath) {
                return outcome;
            }
        }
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
            static_unreachable: _,
            remaining: _,
            link_checks,
            ran_astar,
            corridor_search,
            corridor_fallback,
            detached_retries,
            detached_successes,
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
        self.movement.work.corridor_detach_retries += detached_retries;
        self.movement.work.corridor_detach_successes += detached_successes;
        self.movement.work.path_cost_checks += cost_checks;
        self.movement.work.path_cost_cache_hits += cache_hits;
        self.movement.work.straight_checks += trace_work;
        self.movement.work.smooth_checks += smooth_checks;
        self.movement.work.search_pops += astar_pops;
        self.movement.work.surface_link_checks += link_checks;
        let unit = self.movement.units.get_mut(entity.slot).unwrap();
        unit.request = None;
        if path.is_err() || corridor_fallback || direct {
            unit.guide = None;
        }
        unit.path = route;
        unit.set_straight(
            direct
                || (matches!(&unit.path, super::super::route::Route::Flat(_))
                    && unit.path.front().is_some_and(|next| {
                        (i64::from(next.x) - i64::from(start.x)).abs() > 1
                            || (i64::from(next.y) - i64::from(start.y)).abs() > 1
                    })),
        );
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
                    unit.set_combat_paused(false);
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
                let armed = self
                    .weapons
                    .template_has_weapon(self.entities.templates[entity.slot as usize]);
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
