// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::work_clock::WORK_PER_FRAME;
use engine_schema::ModifierKind;

pub(crate) use crate::operation_charge::ChargeSchedule;

impl OperationRecord {
    fn next_charge_work(&self) -> u128 {
        let clock = self.clock.expect("direct operation clock");
        if let Some(cost) = self.cost
            && self.mode == CostMode::DuringCharge
            && self.paid < cost.amount
        {
            return clock.next_payment_work(cost.amount, self.paid);
        }
        clock.duration_units()
    }

    fn payment_due(&self, frame: u64) -> i64 {
        let Some(cost) = self.cost.filter(|_| self.mode == CostMode::DuringCharge) else {
            return 0;
        };
        self.clock
            .expect("direct operation clock")
            .payment_due(frame, cost.amount, self.paid)
    }
}

impl Sim {
    pub(crate) fn schedule_charge(&mut self, caster: SlotHandle) {
        self.abilities.charge_schedule.remove(caster);
        let spatial = self.is_spatial(caster);
        let Some(session) = self.abilities.session(caster) else {
            return;
        };
        if session.queued.is_some() {
            return;
        }
        let operation = session.operation;
        let record = self.operation_store.record(operation);
        let clock = record.clock.expect("direct operation clock");
        let due = if !record.charge_complete
            && !record.held
            && spatial
            && !record.waiting_for_funds
            && (clock.duration() == 0 || clock.running())
        {
            clock.deadline(record.next_charge_work())
        } else {
            None
        };
        self.operation_store.record_mut(operation).charge_due = due;
        if let Some(due) = due {
            self.abilities
                .charge_schedule
                .set_due(Ready { due, caster }, self.frame);
        }
    }

    pub(crate) fn ability_speed_changed(&mut self, caster: SlotHandle) {
        let Some(session) = self.abilities.session(caster) else {
            return;
        };
        let operation = session.operation;
        let record = self.operation_store.record(operation);
        if session.queued.is_some()
            || !self.is_spatial(caster)
            || record.charge_complete
            || record.waiting_for_funds
            || record.held
        {
            return;
        }
        let rate = self.combined_modifier(caster, ModifierKind::RechargeSpeed);
        self.operation_store
            .record_mut(operation)
            .clock
            .as_mut()
            .expect("direct operation clock")
            .change_rate(self.frame, rate);
        self.schedule_charge(caster);
    }

    pub(crate) fn suspend_ability(&mut self, caster: SlotHandle) {
        if let Some(session) = self.abilities.session(caster) {
            if session.queued.is_none() {
                let record = self.operation_store.record_mut(session.operation);
                record
                    .clock
                    .as_mut()
                    .expect("direct operation clock")
                    .change_rate(self.frame, 0);
                record.charge_due = None;
            }
            self.abilities.ready.remove(caster);
            self.abilities.charge_schedule.remove(caster);
        }
    }

    pub(crate) fn resume_ability(&mut self, caster: SlotHandle) {
        let Some(session) = self.abilities.session(caster) else {
            return;
        };
        if self.cast_is_held(session) {
            return;
        }
        if !self
            .operation_store
            .record(session.operation)
            .charge_complete
        {
            self.ability_speed_changed(caster);
        } else {
            self.abilities.ready.set(Ready {
                due: self.frame,
                caster,
            });
        }
    }

    pub(crate) fn wake_ability_funds(&mut self, house: HouseId, counter: CounterId) {
        let resume_at = self
            .frame
            .saturating_sub(u64::from(!self.abilities.charge_started));
        let casters = self.abilities.charge_schedule.take_funds((house, counter));
        for caster in casters {
            let Some(session) = self.abilities.session(caster) else {
                continue;
            };
            let operation = session.operation;
            self.operation_store.record_mut(operation).waiting_for_funds = false;
            if self.is_spatial(caster) && !self.operation_store.record(operation).held {
                let rate = self.combined_modifier(caster, ModifierKind::RechargeSpeed);
                self.operation_store
                    .record_mut(operation)
                    .clock
                    .as_mut()
                    .expect("direct operation clock")
                    .change_rate(resume_at, rate);
                self.schedule_charge(caster);
            }
        }
    }

    pub(super) fn advance_charges<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        self.abilities.charge_started = true;
        if *fused {
            return;
        }
        let sessions = &self.abilities.sessions;
        let store = &self.operation_store;
        let mut batch = self
            .abilities
            .charge_schedule
            .collect_due(self.frame, |slot| {
                let session = sessions.get(slot)?.as_ref()?;
                Some(Ready {
                    due: store.record(session.operation).charge_due?,
                    caster: session.caster,
                })
            });
        for ready in batch.drain(..) {
            if *fused {
                if self.abilities.session(ready.caster).is_some_and(|s| {
                    self.operation_store.record(s.operation).charge_due == Some(ready.due)
                }) {
                    self.schedule_charge(ready.caster);
                }
                continue;
            }
            if !self.is_spatial(ready.caster)
                || !self.abilities.session(ready.caster).is_some_and(|s| {
                    self.operation_store.record(s.operation).charge_due == Some(ready.due)
                })
            {
                continue;
            }
            self.abilities.work.charge_updates += 1;
            self.advance_charge::<TRACE>(ready.caster);
            self.drain_operation_counters::<TRACE>(derived, fused);
        }
        self.abilities.charge_schedule.reuse_batch(batch);
    }

    fn advance_charge<const TRACE: bool>(&mut self, caster: SlotHandle) {
        let operation = self.abilities.session(caster).unwrap().operation;
        let record = *self.operation_store.record(operation);
        let installment = record.payment_due(self.frame);
        if installment > 0 {
            let counter = record.cost.expect("installment cost").counter;
            let house = record.payer;
            if !self.can_pay_ability(house, counter, installment) {
                if TRACE {
                    self.trace_entity(
                        self.registry.id(caster),
                        RuleTraceEvent::AbilityDiagnostic {
                            ability: Some(record.ability),
                            kind: AbilityDiagnosticKind::InsufficientFunds,
                        },
                    );
                }
                let payable = record.next_charge_work().saturating_sub(WORK_PER_FRAME);
                let record = self.operation_store.record_mut(operation);
                record
                    .clock
                    .as_mut()
                    .expect("direct operation clock")
                    .pause_at(self.frame, payable);
                record.charge_due = None;
                record.waiting_for_funds = true;
                self.abilities.charge_schedule.remove(caster);
                self.abilities
                    .charge_schedule
                    .block((house, counter), caster);
                self.abilities
                    .reject(AbilityDiagnosticKind::InsufficientFunds);
                return;
            }
            self.ability_counter_delta(house, counter, -installment);
            self.operation_store.record_mut(operation).paid += installment;
        }
        let record = self.operation_store.record_mut(operation);
        if record
            .clock
            .expect("direct operation clock")
            .is_complete(self.frame)
        {
            record.charge_complete = true;
            record.charge_due = None;
            self.abilities.charge_schedule.remove(caster);
            self.abilities.ready.set(Ready {
                due: self.frame,
                caster,
            });
        } else {
            self.schedule_charge(caster);
        }
    }
}
