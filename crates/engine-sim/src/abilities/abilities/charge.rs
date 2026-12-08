// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::operation_charge::InstallmentResult;
use engine_schema::ModifierKind;

pub(crate) use crate::operation_charge::ChargeSchedule;

impl Sim {
    pub(crate) fn ability_oldest_due_lateness(&self) -> Option<u64> {
        let due = Self::cast_ready_key(&self.operation_store, self.abilities.ready.head()?).0;
        (due <= self.frame).then(|| self.frame - due)
    }

    fn cast_charge_key(
        store: &OperationStore,
        operation: OperationHandle,
    ) -> (u64, SlotHandle, CastId) {
        let session = store.casts.get(operation).expect("scheduled cast");
        (
            store
                .record(operation)
                .charge_due
                .expect("scheduled charge"),
            session.caster,
            session.id,
        )
    }

    pub(crate) fn remove_charge(&mut self, operation: OperationHandle) {
        let store = &self.operation_store;
        self.abilities
            .charge_schedule
            .remove_by(operation, |op| Self::cast_charge_key(store, op));
    }

    pub(crate) fn schedule_charge(&mut self, operation: OperationHandle) {
        self.remove_charge(operation);
        let Some(session) = self.operation_store.casts.get(operation) else {
            return;
        };
        let record = self.operation_store.record(operation);
        if record.queue.is_some() && record.trigger.weapon().is_none() {
            return;
        }
        let clock = record.clock.expect("direct operation clock");
        let due = if !record.charge_complete
            && !record.held
            && self.is_spatial(session.caster)
            && !record.waiting_for_funds
            && (clock.duration() == 0 || clock.running())
        {
            clock.deadline(record.next_charge_work())
        } else {
            None
        };
        self.operation_store.record_mut(operation).charge_due = due;
        if let Some(due) = due {
            let store = &self.operation_store;
            self.abilities
                .charge_schedule
                .set_due_by(operation, due, self.frame, |op| {
                    Self::cast_charge_key(store, op)
                });
        }
    }

    pub(crate) fn ability_speed_changed(&mut self, caster: SlotHandle) {
        for operation in self.operation_store.casts.for_caster(caster) {
            let record = *self.operation_store.record(operation);
            if self.rules.abilities[record.ability.0 as usize]
                .search_area
                .is_some()
            {
                let executing = self
                    .operation_store
                    .casts
                    .get(operation)
                    .is_some_and(|s| s.executing);
                if executing {
                    continue;
                }
                if self.combined_modifier(caster, ModifierKind::AttackSpeed) == 0 {
                    self.remove_cast_ready(operation);
                    self.remove_charge(operation);
                    if !record.charge_complete {
                        let current = self.operation_store.record_mut(operation);
                        if let Some(clock) = current.clock.as_mut() {
                            clock.change_rate(self.frame, 0);
                        }
                        current.charge_due = None;
                    }
                    continue;
                }
                if record.charge_complete
                    && !record.held
                    && !record.waiting_for_funds
                    && self.is_spatial(caster)
                {
                    self.resume_cast(operation);
                    continue;
                }
            }
            self.ability_operation_speed_changed(operation);
        }
    }

    fn ability_operation_speed_changed(&mut self, operation: OperationHandle) {
        let Some(session) = self.operation_store.casts.get(operation) else {
            return;
        };
        let caster = session.caster;
        let record = self.operation_store.record(operation);
        if (record.queue.is_some() && record.trigger.weapon().is_none())
            || !self.is_spatial(caster)
            || record.charge_complete
            || record.waiting_for_funds
            || record.held
        {
            return;
        }
        let modifier = if record.queue.is_some() {
            ModifierKind::BuildSpeed
        } else {
            ModifierKind::RechargeSpeed
        };
        let rate = self.combined_modifier(caster, modifier);
        self.operation_store
            .record_mut(operation)
            .clock
            .as_mut()
            .expect("direct operation clock")
            .change_rate(self.frame, rate);
        self.schedule_charge(operation);
    }

    pub(crate) fn suspend_ability(&mut self, caster: SlotHandle) {
        for operation in self.operation_store.casts.for_caster(caster) {
            self.remove_cast_ready(operation);
            self.remove_charge(operation);
            let record = self.operation_store.record_mut(operation);
            if record.queue.is_none() || record.trigger.weapon().is_some() {
                record
                    .clock
                    .as_mut()
                    .expect("direct operation clock")
                    .change_rate(self.frame, 0);
                record.charge_due = None;
            }
        }
    }

    pub(crate) fn resume_ability(&mut self, caster: SlotHandle) {
        for operation in self.operation_store.casts.for_caster(caster) {
            self.resume_cast(operation);
        }
    }

    pub(super) fn resume_cast(&mut self, operation: OperationHandle) {
        let Some(session) = self.operation_store.casts.get(operation) else {
            return;
        };
        if self.cast_is_held(session) || self.operation_store.record(operation).waiting_for_funds {
            return;
        }
        if self.targeted_ability_disabled(
            session.caster,
            self.operation_store.record(operation).ability,
        ) {
            return;
        }
        if !self.operation_store.record(operation).charge_complete {
            self.ability_operation_speed_changed(operation);
        } else {
            let mut due = self
                .operation_store
                .casts
                .get_mut(operation)
                .unwrap()
                .ready_after_funds
                .take()
                .unwrap_or(self.frame)
                .max(self.frame);
            if let Some(next) = self.operation_store.record(operation).next_shot_due {
                due = due.max(next);
            }
            self.set_cast_ready(operation, due);
        }
    }

    pub(crate) fn wake_ability_operations(&mut self, operations: &[OperationHandle]) {
        let resume_at = self
            .frame
            .saturating_sub(u64::from(!self.abilities.charge_started));
        for &operation in operations {
            let Some(session) = self.operation_store.casts.get(operation) else {
                continue;
            };
            let caster = session.caster;
            let Some(record) = self.operation_store.get(operation) else {
                continue;
            };
            if !record.waiting_for_funds || record.queue.is_some_and(|queue| !queue.casting) {
                continue;
            }
            self.operation_store.record_mut(operation).waiting_for_funds = false;
            if self.is_spatial(caster) && !self.operation_store.record(operation).held {
                if self.targeted_ability_disabled(
                    caster,
                    self.operation_store.record(operation).ability,
                ) {
                    continue;
                }
                if self.operation_store.record(operation).charge_complete {
                    self.resume_cast(operation);
                    continue;
                }
                if self.operation_store.record(operation).queue.is_some()
                    && self
                        .operation_store
                        .record(operation)
                        .trigger
                        .weapon()
                        .is_none()
                {
                    continue;
                }
                let modifier = if self.operation_store.record(operation).queue.is_some() {
                    ModifierKind::BuildSpeed
                } else {
                    ModifierKind::RechargeSpeed
                };
                let rate = self.combined_modifier(caster, modifier);
                self.operation_store
                    .record_mut(operation)
                    .clock
                    .as_mut()
                    .expect("direct operation clock")
                    .change_rate(resume_at, rate);
                self.schedule_charge(operation);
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
        let store = &self.operation_store;
        let mut batch = self.abilities.charge_schedule.collect_due_by(
            self.frame,
            |slot| {
                store
                    .casts
                    .at_slot(slot)
                    .filter(|&op| store.record(op).charge_due.is_some())
            },
            |op| Self::cast_charge_key(store, op).0,
            |op| Self::cast_charge_key(store, op),
        );
        for operation in batch.drain(..) {
            let Some(session) = self.operation_store.casts.get(operation) else {
                continue;
            };
            let caster = session.caster;
            if *fused {
                if self.operation_store.record(operation).charge_due.is_some() {
                    self.schedule_charge(operation);
                }
                continue;
            }
            if !self.is_spatial(caster)
                || self.operation_store.record(operation).charge_due.is_none()
            {
                continue;
            }
            self.abilities.work.charge_updates += 1;
            self.advance_charge::<TRACE>(operation);
            self.drain_operation_counters::<TRACE>(derived, fused);
        }
        self.abilities.charge_schedule.reuse_batch(batch);
    }

    pub(crate) fn advance_charge<const TRACE: bool>(&mut self, operation: OperationHandle) {
        let caster = self
            .operation_store
            .casts
            .get(operation)
            .expect("live cast")
            .caster;
        self.remove_charge(operation);
        if self.targeted_ability_disabled(caster, self.operation_store.record(operation).ability) {
            let record = self.operation_store.record_mut(operation);
            record
                .clock
                .as_mut()
                .expect("ability clock")
                .change_rate(self.frame, 0);
            record.charge_due = None;
            return;
        }
        if self
            .operation_store
            .record(operation)
            .trigger
            .weapon()
            .is_some()
        {
            let mut budget = self.area_work_remaining;
            let valid = self.validate_weapon_operation(operation, &mut budget);
            self.area_work_remaining = budget;
            match valid {
                Ok(true) => {}
                Ok(false) => {
                    self.cancel_weapon_operation(operation);
                    return;
                }
                Err(()) => {
                    self.operation_store.record_mut(operation).charge_due =
                        Some(self.frame.saturating_add(1));
                    let store = &self.operation_store;
                    self.abilities.charge_schedule.set_due_by(
                        operation,
                        self.frame.saturating_add(1),
                        self.frame,
                        |op| Self::cast_charge_key(store, op),
                    );
                    return;
                }
            }
        }
        let record = self.operation_store.record(operation);
        let def = &self.rules.abilities[record.ability.0 as usize];
        let atomic_instant_shot = record.trigger.weapon().is_some()
            && record.queue.is_none()
            && def.burst > 1
            && def.charge_time.unwrap_or(0) == 0
            && def.cast_steps.is_empty()
            && def.produce_entity.is_none();
        if !atomic_instant_shot
            && let InstallmentResult::InsufficientFunds =
                self.settle_operation_installment(operation)
        {
            if TRACE {
                let ability = self.operation_store.record(operation).ability;
                self.trace_entity(
                    self.registry.id(caster),
                    RuleTraceEvent::AbilityDiagnostic {
                        ability: Some(ability),
                        kind: AbilityDiagnosticKind::InsufficientFunds,
                    },
                );
            }
            self.operation_store.record_mut(operation).charge_due = None;
            self.abilities
                .reject(AbilityDiagnosticKind::InsufficientFunds);
            return;
        }
        let record = self.operation_store.record_mut(operation);
        if record
            .clock
            .expect("direct operation clock")
            .is_complete(self.frame)
        {
            record.charge_complete = true;
            record.charge_due = None;
            self.set_cast_ready(operation, self.frame);
        } else {
            self.schedule_charge(operation);
        }
    }
}
