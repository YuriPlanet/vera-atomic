// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared route-cycle scheduling for entity-filter endpoints.

use super::{RouteSignal, STALLED_FRAMES, Task, WORK_PER_TASK};
use crate::{SlotTarget, gather::Gather};
use engine_schema::RouteCycleSource;

impl crate::Sim {
    pub(super) fn advance_entity_route(
        &mut self,
        gather: &mut Gather,
        mut task: Task,
        budget: &mut usize,
        signals: &mut Vec<RouteSignal>,
    ) {
        let template = self.entities.templates[task.owner.slot as usize];
        let Some(cycle) = self.rules.templates()[template.0 as usize]
            .route_cycle
            .as_ref()
        else {
            return;
        };
        let RouteCycleSource::EntityFilter {
            filter: source_filter,
            signal: source_signal,
        } = &cycle.source
        else {
            return;
        };
        let (source_filter, source_signal) = (*source_filter, *source_signal);
        let Some(&counter) = cycle.counters.first() else {
            return;
        };
        let Some(value) = self.counter_slot(SlotTarget::Entity(task.owner), counter) else {
            return;
        };
        let counter_def = &self.rules.counters()[counter.0 as usize];
        let (min, max) = (counter_def.min, counter_def.max);
        let (depot_filter, depot_signal, period) =
            (Some(cycle.depot.filter), cycle.signal, cycle.period);
        let switched = (!task.returning && value >= max) || (task.returning && value <= min);
        if switched {
            task.returning = !task.returning;
            task.depot = None;
            task.depot_anchor = None;
            task.depot_template = None;
            task.destination = None;
            task.issued = None;
            task.failed_depot = None;
            task.failed_destination = None;
            task.prefer_other_depot = false;
            task.cursor = 0;
            task.subcursor = 0;
            task.best = None;
            task.progress_frame = self.frame;
        }
        let filter = if task.returning {
            depot_filter
        } else {
            Some(source_filter)
        };
        let signal = if task.returning {
            depot_signal
        } else {
            Some(source_signal)
        };
        let cost = filter
            .and_then(|id| gather.filter_costs.get(id.0 as usize))
            .copied()
            .unwrap_or(0);
        let position = self
            .spatial_pose_slot(task.owner)
            .expect("validated route actor")
            .position;
        let current = position.cell_floor();
        let progress_position = (position.x.to_bits(), position.y.to_bits());
        if progress_position != task.last_progress_position {
            task.last_progress_position = progress_position;
            task.progress_frame = self.frame;
        }
        if current != task.last_cell {
            task.last_cell = current;
        }
        let mut work = (*budget).min(WORK_PER_TASK.max(cost.saturating_add(2)));
        let before = work;
        if let Some(endpoint) = task.depot {
            let valid = self
                .spatial_pose_slot(endpoint)
                .is_some_and(|pose| Some(pose.position.cell_floor()) == task.depot_anchor)
                && self.template_slot(endpoint) == task.depot_template;
            let valid = if valid {
                match self.valid_endpoint(
                    task.owner,
                    endpoint,
                    filter,
                    cost,
                    &mut work,
                    task.returning,
                ) {
                    Ok(valid) => valid,
                    Err(()) => {
                        *budget -= before - work;
                        gather.diagnostic = Some(self.frame);
                        gather.put(task, self.frame.saturating_add(1));
                        return;
                    }
                }
            } else {
                false
            };
            let stalled = self.frame.saturating_sub(task.progress_frame) >= STALLED_FRAMES;
            if !valid || stalled {
                task.failed_depot = Some(endpoint);
                task.failed_destination = task.destination;
                task.prefer_other_depot = true;
                task.depot = None;
                task.destination = None;
                task.depot_anchor = None;
                task.depot_template = None;
                task.issued = None;
                task.cursor = 0;
                task.subcursor = 0;
                task.best = None;
                task.progress_frame = self.frame;
            }
        }
        if task.destination.is_none() {
            let same_house = task.returning;
            self.choose_endpoint(&mut task, filter, cost, &mut work, same_house);
        }
        let at_destination = if let Some(cell) = task.destination {
            match self.route_at_destination(task.owner, cell, &mut work) {
                Ok(value) => value,
                Err(()) => {
                    *budget -= before - work;
                    gather.diagnostic = Some(self.frame);
                    gather.put(task, self.frame.saturating_add(1));
                    return;
                }
            }
        } else {
            false
        };
        if let (Some(endpoint), Some(destination), Some(signal)) =
            (task.depot, task.destination, signal)
        {
            if at_destination {
                let reserve = cost.saturating_add(1);
                if budget.saturating_sub(before - work) >= reserve {
                    *budget -= reserve;
                    signals.push(RouteSignal {
                        entity: task.owner,
                        endpoint,
                        house: task.house,
                        signal,
                        source: task.source,
                        returning: task.returning,
                        destination,
                        anchor: task.depot_anchor,
                        template: task.depot_template,
                        filter,
                        filter_work: cost,
                    });
                } else {
                    gather.diagnostic = Some(self.frame);
                }
            } else if task.issued != Some(destination)
                && self.issue_route_move(task.owner, destination)
            {
                task.issued = Some(destination);
                task.progress_frame = self.frame;
            }
        }
        *budget -= before - work;
        let delay = if task.destination.is_some() && !at_destination || task.cursor != 0 {
            1
        } else {
            period
        };
        gather.put(task, self.frame.saturating_add(delay));
    }
}
