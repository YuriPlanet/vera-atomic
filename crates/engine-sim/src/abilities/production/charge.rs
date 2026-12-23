// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::operation_charge::InstallmentResult;

impl Sim {
    pub(crate) fn wake_production_operations(
        &mut self,
        operations: &[OperationHandle],
    ) -> Vec<OperationHandle> {
        let resume_at = self
            .frame
            .saturating_sub(u64::from(!self.production.charge_started));
        let mut owners: Vec<_> = operations
            .iter()
            .filter_map(|&operation| {
                let queue = self.operation_store.get(operation)?.queue?;
                if queue.casting() {
                    return None;
                }
                Some((queue.lane, operation))
            })
            .collect();
        owners.sort_unstable();
        owners.dedup();
        let mut deferred = Vec::new();
        for group in owners.chunk_by(|a, b| a.0 == b.0) {
            let handle = group[0].0;
            if self.production.registry.key(handle).is_none() {
                continue;
            }
            let index = handle.slot as usize;
            let Some(lane) = self.production.lanes.get_mut(index).and_then(Option::take) else {
                deferred.extend(group.iter().map(|entry| entry.1));
                continue;
            };
            self.unschedule_production_lane(&lane);
            let assigned = self.lane_assignments(&lane);
            for &(_, order) in group {
                let record = *self.operation_store.record(order);
                if record.waiting_on.is_none() {
                    continue;
                }
                let rate = assigned
                    .iter()
                    .find(|(index, _)| lane.orders[*index] == order)
                    .map_or(0, |(_, factory)| {
                        self.ability_charge_rate(*factory, record.ability)
                    });
                let record = self.operation_store.record_mut(order);
                record.waiting_on = None;
                if let Some(clock) = &mut record.clock {
                    clock.change_rate(resume_at, if record.held { 0 } else { rate });
                }
            }
            self.reschedule_next(lane);
        }
        deferred
    }

    pub(super) fn advance_production_charges<const TRACE: bool, const OBSERVE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
        stats: &mut FrameStats,
    ) {
        self.production.charge_started = true;
        if *fused {
            return;
        }
        let store = &self.operation_store;
        let mut batch = self.production.charge_schedule.collect_due_by(
            self.frame,
            |slot| store.handle_at(slot),
            |op| op.charge_due(store, &self.rules).unwrap_or(u64::MAX),
            |op| production_charge_key(store, &self.rules, op),
        );
        for ready in batch.drain(..) {
            let Some(queue) = self
                .operation_store
                .get(ready)
                .and_then(|record| record.queue)
            else {
                continue;
            };
            if *fused {
                // A due heap entry was removed while collecting; put it back.
                if self
                    .production
                    .lanes
                    .get(queue.lane.slot as usize)
                    .and_then(Option::as_ref)
                    .is_some_and(|lane| lane.handle == queue.lane && lane.charge == Some(ready))
                {
                    let store = &self.operation_store;
                    let due = ready
                        .charge_due(store, &self.rules)
                        .expect("scheduled charge");
                    self.production
                        .charge_schedule
                        .set_due_by(ready, due, self.frame, |op| {
                            production_charge_key(store, &self.rules, op)
                        });
                }
                continue;
            }
            let index = queue.lane.slot as usize;
            let Some(lane) = self.production.lanes.get_mut(index).and_then(Option::take) else {
                continue;
            };
            if lane.handle != queue.lane
                || lane.charge != Some(ready)
                || !ready
                    .charge_due(&self.operation_store, &self.rules)
                    .is_some_and(|due| due <= self.frame)
            {
                self.production.lanes[index] = Some(lane);
                continue;
            }
            self.unschedule_production_lane(&lane);
            for (order_index, _) in self.lane_assignments(&lane) {
                let order = lane.orders[order_index];
                let Some(due) = order
                    .charge_due(&self.operation_store, &self.rules)
                    .filter(|&due| due <= self.frame)
                else {
                    continue;
                };
                if OBSERVE {
                    stats.production_charge_due_processed += 1;
                    stats.production_charge_due_max_lateness = stats
                        .production_charge_due_max_lateness
                        .max(self.frame.saturating_sub(due));
                }
                if let InstallmentResult::InsufficientFunds =
                    self.settle_operation_installment(order)
                {
                    self.production.diagnostics.push(ProductionDiagnostic {
                        kind: ProductionDiagnosticKind::InsufficientFunds,
                    });
                    if TRACE {
                        let ability = self.operation_store.record(order).ability;
                        self.trace_entity(
                            self.registry.id(order.executor(&self.operation_store)),
                            RuleTraceEvent::ProductionDiagnostic {
                                ability: Some(ability),
                                kind: ProductionDiagnosticKind::InsufficientFunds,
                            },
                        );
                    }
                }
            }
            self.reschedule_next(lane);
            self.drain_operation_counters::<TRACE>(derived, fused);
        }
        self.production.charge_schedule.reuse_batch(batch);
    }
}
