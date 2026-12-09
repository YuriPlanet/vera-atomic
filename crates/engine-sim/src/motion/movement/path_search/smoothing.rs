// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Apply geometric smoothing with the same terrain, occupancy, and edge policies as A*.

use super::*;
use crate::search::SMOOTH_LIMIT;
use engine_map::{SurfaceId, SurfaceNode};
use engine_schema::PathSmoothing;

pub(super) struct Finishing<'a, 'r> {
    pub sim: &'a Sim,
    pub job: PathJob,
    pub context: &'a path_cost::PathCostContext<'a>,
    pub snapshot: Option<&'a crate::threat::ThreatSnapshot>,
    pub trail: Option<&'a crate::following_trail::TrailCache>,
    pub remaining: &'r mut usize,
    pub checks: &'r mut usize,
    pub hits: &'r mut usize,
    pub cache: &'r mut PathCostCache,
}

impl Finishing<'_, '_> {
    pub fn flat(&mut self, path: &mut VecDeque<CellCoord>) -> usize {
        let from_center = self.sim.entities.positions[self.job.entity.slot as usize]
            == straight::center(self.job.start);
        let mode = if from_center
            && (self.context.access.slots == engine_schema::SubCellSlots::One
                || self.job.nonexclusive)
        {
            self.sim.rules.pathfinding.path_smoothing
        } else {
            PathSmoothing::Octile
        };
        self.run(SurfaceId(0), self.job.start, mode, path, SMOOTH_LIMIT)
    }

    pub fn surface(
        &mut self,
        start: SurfaceNode,
        path: &mut VecDeque<crate::search::SurfacePathStep>,
    ) -> usize {
        if path.len() < 2 {
            return 0;
        }
        let max_work = (*self.remaining).min(SMOOTH_LIMIT);
        let mut result = VecDeque::with_capacity(path.len());
        let mut run = VecDeque::new();
        let mut anchor = start;
        let mut work = 0;
        while !path.is_empty() {
            if work >= max_work || *self.remaining == 0 {
                result.append(path);
                break;
            }
            if let Some(step) = path.pop_front_if(|step| step.via_link) {
                anchor = step.node;
                result.push_back(step);
                continue;
            }
            while let Some(step) = path.front() {
                if step.via_link {
                    break;
                }
                run.push_back(step.node.cell);
                path.pop_front();
            }
            // A link can require the exact heading of the preceding step.
            let entry = path
                .front()
                .filter(|step| step.via_link)
                .and_then(|_| run.pop_back());
            work += self.run(
                anchor.surface,
                anchor.cell,
                PathSmoothing::Octile,
                &mut run,
                max_work - work,
            );
            run.extend(entry);
            if let Some(last) = run.back() {
                anchor.cell = *last;
            }
            result.extend(run.drain(..).map(|cell| crate::search::SurfacePathStep {
                node: SurfaceNode { cell, ..anchor },
                via_link: false,
            }));
        }
        *path = result;
        work
    }

    fn run(
        &mut self,
        surface: SurfaceId,
        start: CellCoord,
        mode: PathSmoothing,
        path: &mut VecDeque<CellCoord>,
        work_limit: usize,
    ) -> usize {
        if path.len() < 2 {
            return 0;
        }
        let map = self.sim.map.as_ref().expect("ground search has a map");
        let locomotor = &self.sim.rules.locomotors[self.job.locomotor];
        let cap = (*self.remaining / 2).min(work_limit);
        let mut work_budget = cap;
        *self.remaining -= cap;
        smooth_path(
            start,
            mode,
            &mut work_budget,
            (
                self.sim.rules.pathfinding.orthogonal_step_cost,
                self.sim.rules.pathfinding.diagonal_step_cost,
                self.sim.rules.pathfinding.turn_cost,
            ),
            |from, to| {
                let (from, to) = (
                    SurfaceNode {
                        surface,
                        cell: from,
                    },
                    SurfaceNode { surface, cell: to },
                );
                if !self.sim.path_cross_playable(self.job.entity, from, to)
                    || trail::multiplier(self.trail, from, to) != 1
                    || (mode == PathSmoothing::DirectRay
                        && kinematics::slope_factor_node(map, locomotor, from, to) != 1_i64 << 32)
                    || !crate::search::can_cross_surface(
                        map,
                        from,
                        to,
                        self.context.profile,
                        &|node| self.sim.surface_enabled(node),
                    )
                {
                    return None;
                }
                if from.cell.x != to.cell.x
                    && from.cell.y != to.cell.y
                    && self.context.profile.corner_mode == engine_schema::CornerMode::Strict
                {
                    for cell in [
                        CellCoord {
                            x: from.cell.x,
                            y: to.cell.y,
                        },
                        CellCoord {
                            x: to.cell.x,
                            y: from.cell.y,
                        },
                    ] {
                        if !matches!(
                            static_surface::side_weight(
                                self.sim,
                                self.job,
                                (cell, surface),
                                self.remaining,
                                self.checks,
                            ),
                            Ok(Some(_))
                        ) || !matches!(
                            self.sim.smoothing_occupancy_allowed(
                                self.context,
                                SurfaceNode { cell, surface },
                                self.remaining,
                                self.checks,
                            ),
                            Ok(true)
                        ) {
                            return None;
                        }
                    }
                }
                if !matches!(
                    self.sim.smoothing_occupancy_allowed(
                        self.context,
                        to,
                        self.remaining,
                        self.checks,
                    ),
                    Ok(true)
                ) {
                    return None;
                }
                let index = map.node_index(to).expect("crossing destination").as_usize();
                let value = if let Some(value) = self.cache.get(index) {
                    let left = self.remaining.checked_sub(1)?;
                    *self.remaining = left;
                    *self.checks += 1;
                    *self.hits += 1;
                    value
                } else {
                    let Ok(value) =
                        self.sim
                            .path_cell_cost_node(self.context, to, self.remaining, self.checks)
                    else {
                        return None;
                    };
                    self.cache.insert(index, value);
                    value
                };
                if threat::cost(self.sim, self.snapshot, self.job, to.cell) != 0 {
                    return None;
                }
                let (base, penalty) = value?;
                if penalty != 0 {
                    return None;
                }
                if base == 0 {
                    return Some(0);
                }
                let moving_cost = u64::from(self.sim.rules.pathfinding.moving_ally_cost)
                    .saturating_mul(u64::from(self.sim.rules.pathfinding.orthogonal_step_cost));
                let occupied = self
                    .sim
                    .movement
                    .occupants_node(to)
                    .into_iter()
                    .flatten()
                    .any(|actor| {
                        actor != self.job.entity
                            && self.context.excluded.binary_search(&actor).is_err()
                    });
                (self.context.urgency == 0
                    && occupied
                    && self.sim.rules.pathfinding.passage_rules.is_empty()
                    && base == moving_cost)
                    .then_some(base)
            },
            path,
        );
        *self.remaining += work_budget;
        cap - work_budget
    }
}

#[cfg(test)]
#[path = "smoothing_tests.rs"]
mod tests;
