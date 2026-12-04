// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::operation_store::{TriggerContext, WeaponTrigger};

impl Sim {
    pub(crate) fn find_executing_weapon_cast(
        &self,
        caster: SlotHandle,
        id: CastId,
        stage: u16,
    ) -> Option<OperationHandle> {
        let operation = self.operation_store.casts.find(caster, id)?;
        let session = self.operation_store.casts.get(operation)?;
        (session.executing
            && session.stage == stage
            && self
                .operation_store
                .record(operation)
                .trigger
                .weapon()
                .is_some())
        .then_some(operation)
    }
    /// Wait only after a weapon stage has previewed an actual payable effect.
    pub(crate) fn wait_weapon_cast_payment(&mut self, operation: OperationHandle) -> bool {
        let Some(record) = self.operation_store.get(operation).copied() else {
            return false;
        };
        let Some(cost) = record.cost else {
            return false;
        };
        let amount = cost.amount - record.paid;
        if amount <= 0 || self.can_pay_ability(record.payer, cost.counter, amount) {
            return false;
        }
        let Some(session) = self.operation_store.casts.get_mut(operation) else {
            return false;
        };
        session.ready_after_funds = Some(self.frame.saturating_add(1));
        self.operation_store.record_mut(operation).waiting_for_funds = true;
        self.operation_store.block_funds(operation);
        self.abilities
            .reject(AbilityDiagnosticKind::InsufficientFunds);
        true
    }

    pub(crate) fn weapon_cast_can_pay(&self, operation: OperationHandle) -> bool {
        let Some(record) = self.operation_store.get(operation) else {
            return false;
        };
        let Some(cost) = record.cost else { return true };
        let amount = cost.amount - record.paid;
        amount <= 0 || self.can_pay_ability(record.payer, cost.counter, amount)
    }

    /// Settle one shot at its first irreversible gameplay commit.
    pub(crate) fn commit_weapon_cast_effect(&mut self, operation: OperationHandle) {
        let Some(session) = self.operation_store.casts.get_mut(operation) else {
            return;
        };
        if session.weapon_effectful {
            return;
        }
        session.weapon_effectful = true;
        let weapon = self.operation_store.record(operation).trigger.weapon();
        self.operation_store.record_mut(operation).paid = 0;
        if let Some(weapon) = weapon {
            self.suppress_weapon_retrigger(weapon.shooter, weapon.weapon_index);
        }
    }

    pub(crate) fn weapon_cast_effectful(&self, operation: OperationHandle) -> bool {
        self.operation_store
            .casts
            .get(operation)
            .is_some_and(|session| session.weapon_effectful)
    }
    pub(super) fn mount_operation_cast(
        &mut self,
        caster: SlotHandle,
        operation: OperationHandle,
        retain: bool,
    ) -> Result<CastId, AbilityDiagnosticKind> {
        if self.abilities.exhausted {
            return Err(AbilityDiagnosticKind::IdExhausted);
        }
        let id = CastId(self.abilities.next_id);
        if let Some(next) = self.abilities.next_id.checked_add(1) {
            self.abilities.next_id = next;
        } else {
            self.abilities.exhausted = true;
        }
        if retain {
            self.operation_store.retain(operation);
        }
        self.operation_store.casts.insert(
            operation,
            Session {
                id,
                caster,
                operation,
                caster_index: 0,
                stage: 0,
                selection: None,
                previous_cell: None,
                weapon_effectful: false,
                captured: Vec::new(),
                watcher_indices: Vec::new(),
                executing: false,
                invalidated: false,
                ready_due: None,
                ready_after_funds: None,
            },
        );
        Ok(id)
    }

    /// Admit a previously selected weapon trigger into the shared operation store.
    pub(crate) fn start_weapon_operation(
        &mut self,
        ability: AbilityId,
        trigger: WeaponTrigger,
    ) -> Option<OperationHandle> {
        if self
            .weapon_operation(trigger.shooter, trigger.weapon_index)
            .is_some()
        {
            return None;
        }
        let house = self.owner_slot(trigger.shooter)?;
        let def = self.rules.abilities.get(ability.0 as usize)?;
        let cost = def.cost;
        let mode = def.cost_mode.unwrap_or(CostMode::Prepay);
        if def.queue_manager.is_some() {
            let operation = self.enqueue_weapon_operation(ability, trigger)?;
            if !self.register_weapon_operation(trigger.shooter, trigger.weapon_index, operation) {
                self.cancel_weapon_queue_operation(operation, true);
                return None;
            }
            return Some(operation);
        }
        if self.abilities.exhausted {
            return None;
        }
        let payer = self.resolve_operation_payer(trigger.shooter, house, cost)?;
        let upfront = OperationRecord::upfront_cost(cost, mode);
        if trigger.next_shot_due.is_none()
            && upfront.is_some_and(|cost| !self.operation_payment_allowed(payer, cost))
        {
            return None;
        }
        let duration = def.charge_time.unwrap_or(0) as u64;
        let rate =
            self.combined_modifier(trigger.shooter, engine_schema::ModifierKind::RechargeSpeed);
        let operation = self.create_operation(
            ability,
            house,
            payer,
            Some(WorkClock::new(duration, self.frame, rate)),
        );
        {
            let record = self.operation_store.record_mut(operation);
            record.trigger = TriggerContext::Weapon(trigger);
            if trigger.next_shot_due.is_some() {
                record.paid = 0;
                record.charge_complete = true;
            }
        }
        if !self.register_weapon_operation(trigger.shooter, trigger.weapon_index, operation) {
            self.release_operation(operation);
            return None;
        }
        self.mount_operation_cast(trigger.shooter, operation, false)
            .expect("cast id checked");
        if let Some(due) = trigger.next_shot_due {
            self.set_cast_ready(operation, due);
        } else {
            if let Some(cost) = upfront
                && let Some(event) =
                    self.operation_debit(payer.expect("cost has payer"), cost.counter, cost.amount)
            {
                self.operation_counter_events.push(event);
            }
            self.schedule_charge(operation);
        }
        Some(operation)
    }

    pub(crate) fn cancel_weapon_operation(&mut self, operation: OperationHandle) {
        self.cancel_weapon_operation_retiring(operation, true, &[]);
    }

    fn cancel_weapon_operation_retiring(
        &mut self,
        operation: OperationHandle,
        refund: bool,
        retiring: &[SlotHandle],
    ) {
        let Some(record) = self.operation_store.get(operation).copied() else {
            return;
        };
        let Some(weapon) = record.trigger.weapon() else {
            return;
        };
        if self.operation_committing(operation) {
            return;
        }
        if self
            .operation_store
            .casts
            .get(operation)
            .is_some_and(|session| session.executing)
        {
            self.operation_store
                .casts
                .get_mut(operation)
                .unwrap()
                .invalidated = true;
            return;
        }
        if record.queue.is_some() {
            if refund {
                self.credit_operation_refund(record, retiring);
            }
            if !self.cancel_weapon_queue_operation(operation, false) {
                self.unregister_weapon_operation(weapon.shooter, weapon.weapon_index, operation);
            }
        } else if self.operation_store.casts.get(operation).is_some() {
            self.remove_cast_retiring(operation, refund, retiring);
        } else {
            self.unregister_weapon_operation(weapon.shooter, weapon.weapon_index, operation);
            if refund {
                self.credit_operation_refund(record, retiring);
            }
            self.release_operation(operation);
        }
    }

    pub(crate) fn cancel_weapon_operations(&mut self, shooter: SlotHandle) -> bool {
        let operations: Vec<_> = self.weapon_operations(shooter).collect();
        let any = !operations.is_empty();
        for operation in operations {
            self.cancel_weapon_operation(operation);
        }
        any
    }

    pub(crate) fn retire_weapon_operations(
        &mut self,
        shooter: SlotHandle,
        refund: bool,
        retiring: &[SlotHandle],
    ) {
        let mut operations: Vec<_> = self.weapon_operations(shooter).collect();
        operations.sort_unstable();
        for operation in operations {
            self.cancel_weapon_operation_retiring(operation, refund, retiring);
        }
    }

    /// A burst retains one operation, but settles and charges each shot separately.
    pub(super) fn begin_next_weapon_shot<const TRACE: bool>(
        &mut self,
        operation: OperationHandle,
    ) -> bool {
        let record = *self.operation_store.record(operation);
        let Some(mut weapon) = record.trigger.weapon() else {
            return true;
        };
        let Some(due) = weapon.next_shot_due else {
            return true;
        };
        if self.frame < due {
            self.set_cast_ready(operation, due);
            return false;
        }
        let mut budget = self.area_work_remaining;
        let allowed = self.weapon_start_condition_allowed(operation, &mut budget);
        self.area_work_remaining = budget;
        match allowed {
            Ok(true) => {}
            Ok(false) => {
                self.cancel_weapon_operation(operation);
                return false;
            }
            Err(()) => {
                self.set_cast_ready(operation, self.frame.saturating_add(1));
                return false;
            }
        }
        let upfront = OperationRecord::upfront_cost(record.cost, record.mode);
        if upfront.is_some_and(|cost| !self.operation_payment_allowed(record.payer, cost)) {
            self.operation_store.record_mut(operation).waiting_for_funds = true;
            self.operation_store.block_funds(operation);
            self.abilities
                .reject(AbilityDiagnosticKind::InsufficientFunds);
            return false;
        }
        if let Some(cost) = upfront
            && let Some(event) = self.operation_debit(
                record.payer.expect("cost has payer"),
                cost.counter,
                cost.amount,
            )
        {
            self.operation_counter_events.push(event);
        }
        let duration = self.rules.abilities[record.ability.0 as usize]
            .charge_time
            .unwrap_or(0) as u64;
        let modifier = if record.queue.is_some() {
            engine_schema::ModifierKind::BuildSpeed
        } else {
            engine_schema::ModifierKind::RechargeSpeed
        };
        let rate = self.combined_modifier(weapon.shooter, modifier);
        weapon.next_shot_due = None;
        let current = self.operation_store.record_mut(operation);
        current.trigger = TriggerContext::Weapon(weapon);
        current.paid = upfront.map_or(0, |cost| cost.amount);
        current.refund_committed = false;
        current.clock = Some(WorkClock::new(duration, self.frame, rate));
        current.charge_complete = false;
        if duration == 0 {
            self.advance_charge::<TRACE>(operation);
        } else {
            self.schedule_charge(operation);
        }
        false
    }

    pub(super) fn complete_weapon_shot(&mut self, operation: OperationHandle) {
        let Some(record) = self.operation_store.get(operation).copied() else {
            return;
        };
        let Some(mut weapon) = record.trigger.weapon() else {
            return;
        };
        let Some(session) = self.operation_store.casts.get_mut(operation) else {
            return;
        };
        let invalidated = session.invalidated || !self.is_alive_slot(weapon.shooter);
        if weapon.burst_remaining <= 1 {
            self.finish_session_cast(operation, true, false);
            return;
        }
        if invalidated {
            self.cancel_weapon_operation(operation);
            return;
        }
        weapon.burst_remaining -= 1;
        let template = self.entities.templates[weapon.shooter.slot as usize];
        let slot =
            self.rules.templates()[template.0 as usize].weapon_slots[weapon.weapon_index as usize];
        let delay = self.rules.weapon_slots[slot.0 as usize].burst_delay;
        weapon.next_shot_due = Some(self.frame.saturating_add(u64::from(delay)));
        let current = self.operation_store.record_mut(operation);
        current.trigger = TriggerContext::Weapon(weapon);
        current.charge_complete = true;
        current.charge_due = None;
        self.set_cast_capture(operation, Vec::new())
            .expect("empty capture fits");
        let session = self
            .operation_store
            .casts
            .get_mut(operation)
            .expect("live weapon cast");
        session.stage = 0;
        session.selection = None;
        session.previous_cell = None;
        session.weapon_effectful = false;
        self.set_cast_ready(operation, weapon.next_shot_due.expect("burst deadline"));
    }
}
