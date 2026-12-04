// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::abilities::Ready as ChargeReady;
use crate::work_clock::WORK_PER_FRAME;
use engine_schema::ModifierKind;

/// Queue indices occupy a separate scheduler from entity slots.
pub(super) fn lane_owner(index: usize) -> SlotHandle {
    SlotHandle {
        slot: u32::try_from(index).expect("bounded production queue index"),
        generation: 0,
    }
}

impl Sim {
    pub(crate) fn wake_production_funds(&mut self, house: HouseId, counter: CounterId) {
        let resume_at = self
            .frame
            .saturating_sub(u64::from(!self.production.charge_started));
        let owners = self.production.charge_schedule.take_funds((house, counter));
        for owner in owners {
            let index = owner.slot as usize;
            let Some(mut lane) = self.production.lanes.get_mut(index).and_then(Option::take) else {
                continue;
            };
            let manager_id = self.rules.abilities[self
                .operation_store
                .record(lane.orders[0].operation)
                .ability
                .0 as usize]
                .queue_manager
                .expect("validated queue");
            let manager = &self.rules.queue_managers[manager_id.0 as usize];
            let concurrency = match manager.mode {
                Some(QueueMode::MultiThreadParallel) => {
                    usize::from(manager.concurrency.unwrap_or(1))
                }
                _ => 1,
            };
            let assigned = match lane.key {
                QueueKey::Entity(..) if self.is_spatial(lane.factory) => (0..lane.orders.len())
                    .take(concurrency)
                    .map(|index| (index, lane.factory))
                    .collect(),
                QueueKey::Entity(..) => Vec::new(),
                QueueKey::House(..) => self.house_assignments(&lane, concurrency),
            };
            for (order_index, order) in lane.orders.iter_mut().enumerate() {
                let record = *self.operation_store.record(order.operation);
                if !record.waiting_for_funds
                    || record.payer != house
                    || record.cost.is_none_or(|cost| cost.counter != counter)
                {
                    continue;
                }
                let rate = assigned
                    .iter()
                    .find(|(index, _)| *index == order_index)
                    .map_or(0, |(_, factory)| {
                        self.combined_modifier(*factory, ModifierKind::BuildSpeed)
                    });
                let record = self.operation_store.record_mut(order.operation);
                record.waiting_for_funds = false;
                if let Some(clock) = &mut record.clock {
                    clock.change_rate(resume_at, if record.held { 0 } else { rate });
                }
            }
            self.production.unschedule(Ready {
                due: lane.due,
                factory: lane.factory,
                index,
            });
            self.reschedule_next(lane);
        }
    }

    pub(super) fn unregister_waiting_order(&mut self, lane: &Lane, removed: Order) {
        let removed = self.operation_store.record(removed.operation);
        let Some(cost) = removed.cost.filter(|_| removed.waiting_for_funds) else {
            return;
        };
        if !lane.orders.iter().any(|order| {
            let record = self.operation_store.record(order.operation);
            record.waiting_for_funds
                && record.payer == removed.payer
                && record
                    .cost
                    .is_some_and(|other| other.counter == cost.counter)
        }) {
            self.production
                .charge_schedule
                .unblock((removed.payer, cost.counter), lane_owner(lane.index));
        }
    }

    pub(super) fn advance_production_charges<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        self.production.charge_started = true;
        if *fused {
            return;
        }
        let lanes = &self.production.lanes;
        let mut batch = self
            .production
            .charge_schedule
            .collect_due(self.frame, |slot| {
                let lane = lanes.get(slot)?.as_ref()?;
                Some(ChargeReady {
                    due: lane.charge_due?,
                    caster: lane_owner(slot),
                })
            });
        for ready in batch.drain(..) {
            if *fused {
                // A due heap entry was removed while collecting; put it back.
                if self
                    .production
                    .lanes
                    .get(ready.caster.slot as usize)
                    .and_then(Option::as_ref)
                    .is_some_and(|lane| lane.charge_due == Some(ready.due))
                {
                    self.production.charge_schedule.set_due(ready, self.frame);
                }
                continue;
            }
            let index = ready.caster.slot as usize;
            let Some(mut lane) = self.production.lanes.get_mut(index).and_then(Option::take) else {
                continue;
            };
            if lane.charge_due != Some(ready.due) {
                self.production.lanes[index] = Some(lane);
                continue;
            }
            self.production.unschedule(Ready {
                due: lane.due,
                factory: lane.factory,
                index,
            });
            let manager_id = self.rules.abilities[self
                .operation_store
                .record(lane.orders[0].operation)
                .ability
                .0 as usize]
                .queue_manager
                .expect("validated queue");
            let manager = &self.rules.queue_managers[manager_id.0 as usize];
            let concurrency = match manager.mode {
                Some(QueueMode::MultiThreadParallel) => {
                    usize::from(manager.concurrency.unwrap_or(1))
                }
                _ => 1,
            };
            let assigned: Vec<_> = match lane.key {
                QueueKey::Entity(..) if self.is_spatial(lane.factory) => {
                    (0..lane.orders.len()).take(concurrency).collect()
                }
                QueueKey::Entity(..) => Vec::new(),
                QueueKey::House(..) => self
                    .house_assignments(&lane, concurrency)
                    .into_iter()
                    .map(|(index, _)| index)
                    .collect(),
            };
            for (order_index, order) in lane.orders.iter_mut().enumerate() {
                if assigned.binary_search(&order_index).is_err() {
                    continue;
                }
                if !order
                    .charge_due(&self.operation_store)
                    .is_some_and(|due| due <= self.frame)
                {
                    continue;
                }
                let record = *self.operation_store.record(order.operation);
                let cost = record.cost.expect("scheduled paid order");
                let clock = record.clock.expect("scheduled work clock");
                let installment = clock.payment_due(self.frame, cost.amount, record.paid);
                if installment <= 0 {
                    continue;
                }
                let target = SlotTarget::House(record.payer);
                if !self.operation_can_pay(record.payer, cost.counter, installment) {
                    let payable = clock
                        .next_payment_work(cost.amount, record.paid)
                        .saturating_sub(WORK_PER_FRAME);
                    let current = self.operation_store.record_mut(order.operation);
                    current
                        .clock
                        .as_mut()
                        .expect("scheduled work clock")
                        .pause_at(self.frame, payable);
                    current.waiting_for_funds = true;
                    self.production
                        .charge_schedule
                        .block((record.payer, cost.counter), lane_owner(index));
                    self.production.diagnostics.push(ProductionDiagnostic {
                        kind: ProductionDiagnosticKind::InsufficientFunds,
                    });
                    if TRACE {
                        self.trace_entity(
                            self.registry.id(order.factory),
                            RuleTraceEvent::ProductionDiagnostic {
                                ability: Some(record.ability),
                                kind: ProductionDiagnosticKind::InsufficientFunds,
                            },
                        );
                    }
                    continue;
                }
                if self.operation_write_counter(record.payer, cost.counter, -installment) {
                    self.operation_counter_events
                        .push(Event::counter(target, cost.counter, 0));
                }
                self.operation_store.record_mut(order.operation).paid += installment;
            }
            self.reschedule_next(lane);
            self.drain_operation_counters::<TRACE>(derived, fused);
        }
        self.production.charge_schedule.reuse_batch(batch);
    }
}
