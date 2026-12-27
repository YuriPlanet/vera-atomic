// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::operation_store::{TriggerContext, WeaponTrigger};

impl Sim {
    pub(crate) fn find_executing_cast(
        &self,
        caster: impl Into<CastActor>,
        id: CastId,
        stage: u16,
    ) -> Option<OperationHandle> {
        let operation = self.operation_store.casts.find(caster, id)?;
        let session = self.operation_store.casts.get(operation)?;
        (session.executing && session.stage == stage).then_some(operation)
    }
    /// Wait only after a cast stage has previewed an actual payable effect.
    pub(crate) fn wait_cast_payment(&mut self, operation: OperationHandle) -> bool {
        let Some(record) = self.operation_store.get(operation).copied() else {
            return false;
        };
        let Some(basis) = record.payment else {
            return false;
        };
        let Some(gap) = self.funding_gap(record, record.funded_units(), basis.units) else {
            return false;
        };
        let Some(session) = self.operation_store.casts.get_mut(operation) else {
            return false;
        };
        session.ready_after_funds = Some(self.frame.saturating_add(1));
        self.operation_store.block_funds(operation, gap);
        self.abilities
            .reject(AbilityDiagnosticKind::InsufficientFunds);
        true
    }

    pub(crate) fn cast_can_pay(&self, operation: OperationHandle) -> bool {
        let Some(record) = self.operation_store.get(operation) else {
            return false;
        };
        record.payment.is_none_or(|basis| {
            self.funding_gap(*record, record.funded_units(), basis.units)
                .is_none()
        })
    }

    /// Settle one shot at its first irreversible gameplay commit.
    pub(crate) fn commit_cast_effect(&mut self, operation: OperationHandle) {
        let cost = self
            .operation_store
            .record(operation)
            .payment
            .map(|payment| payment.units);
        let ability = self.operation_store.record(operation).ability;
        let operation_scope = self.rules.abilities[ability.0 as usize].cost_scope
            == engine_schema::CostScope::Operation;
        let Some(session) = self.operation_store.casts.get_mut(operation) else {
            return;
        };
        if session.shot_committed {
            return;
        }
        session.shot_committed = true;
        if let Some(observations) = &mut self.presentation {
            observations.transition(operation, crate::OperationPhase::FirstEffect);
        }
        let caster = session.caster;
        let record = self.operation_store.record_mut(operation);
        if operation_scope && let Some(cost) = cost {
            record.operation_paid = cost;
        }
        // Paid is the refundable escrow, not the cost of completed work.
        record.paid = 0;
        if matches!(
            record.trigger,
            crate::operation_store::TriggerContext::Enqueue
        ) && let Some(watches) = &mut self.watches
        {
            watches.receipts.committed(operation, &self.rules);
        }
        if self.rules.abilities[ability.0 as usize]
            .search_area
            .is_some()
            && let Some(entity) = caster.entity()
        {
            self.suppress_weapon_retrigger(entity, ability);
        }
    }

    pub(crate) fn cast_effectful(&self, operation: OperationHandle) -> bool {
        self.operation_store
            .casts
            .get(operation)
            .is_some_and(|session| session.shot_committed)
    }
    pub(super) fn mount_operation_cast(
        &mut self,
        caster: impl Into<CastActor>,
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
        let ability = self.operation_store.record(operation).ability;
        let caster = caster.into();
        self.operation_store.casts.insert(
            operation,
            Session {
                approach: None,
                id,
                caster,
                operation,
                caster_index: 0,
                stage: 0,
                attempt: 0,
                selection: None,
                burst_inputs: Vec::new(),
                previous_target: None,
                shot_committed: false,
                captured: Vec::new(),
                watcher_indices: Vec::new(),
                executing: false,
                invalidated: false,
                ready_due: None,
                ready_after_funds: None,
            },
            ability,
        );
        self.observe_charge_transition(caster, operation, crate::ChargePhase::Started);
        Ok(id)
    }

    /// Admit a previously selected weapon trigger into the shared operation store.
    pub(crate) fn start_weapon_operation(
        &mut self,
        ability: AbilityId,
        trigger: WeaponTrigger,
    ) -> Option<OperationHandle> {
        // The collector rechecks in-flight state under its shared work budget.
        let house = self.owner_slot(trigger.shooter)?;
        let def = self.rules.abilities.get(ability.0 as usize)?;
        let cost = def.costs().first().copied();
        if def.queue_manager.is_some() {
            let operation = self.enqueue_weapon_operation(ability, trigger)?;
            if !self.register_weapon_operation(trigger.shooter, ability, operation) {
                self.cancel_weapon_queue_operation(operation, true);
                return None;
            }
            return Some(operation);
        }
        if self.abilities.exhausted || self.product_order_capacity(house, ability) == 0 {
            return None;
        }
        let payer = self.resolve_operation_payer(trigger.shooter, house, cost)?;
        let upfront = OperationRecord::upfront_cost(def.payment.first());
        if upfront.is_some_and(|cost| !self.can_fund_ability(ability, payer, cost)) {
            return None;
        }
        let duration = def.charge_time.unwrap_or(0) as u64;
        // A zero-charge first shot settles only with its effect transaction.
        // Charged or queued operations retain their ordinary prepayment timing.
        let defer_upfront = def.instant_operation();
        let rate = self.ability_charge_rate(trigger.shooter, ability);
        let operation = self.create_operation(
            ability,
            house,
            payer,
            Some(WorkClock::new(duration, self.frame, rate)),
        );
        {
            let record = self.operation_store.record_mut(operation);
            record.trigger = TriggerContext::Weapon(trigger);
            if defer_upfront {
                record.paid = 0;
            }
        }
        if !self.register_weapon_operation(trigger.shooter, ability, operation) {
            self.release_operation(operation);
            return None;
        }
        self.mount_operation_cast(trigger.shooter, operation, false)
            .expect("cast id checked");
        if !defer_upfront && let Some(cost) = upfront {
            self.debit_installments(*self.operation_store.record(operation), 0, cost.amount);
        }
        self.recruit_on_charge(trigger.shooter, ability);
        self.schedule_charge(operation);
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
                self.unregister_weapon_operation(weapon.shooter, record.ability, operation);
            }
        } else if self.operation_store.casts.get(operation).is_some() {
            self.remove_cast_retiring(operation, refund, retiring);
        } else {
            self.unregister_weapon_operation(weapon.shooter, record.ability, operation);
            if refund {
                self.credit_operation_refund(record, retiring);
            }
            self.release_operation(operation);
        }
    }

    pub(crate) fn cancel_weapon_operations(&mut self, shooter: SlotHandle) -> bool {
        self.release_aim(shooter);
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
    pub(super) fn begin_next_shot<const TRACE: bool>(
        &mut self,
        operation: OperationHandle,
    ) -> bool {
        let record = *self.operation_store.record(operation);
        let Some(due) = record.next_shot_due else {
            return true;
        };
        if self.frame < due {
            self.set_cast_ready(operation, due);
            return false;
        }
        let mut budget = self.area_work_remaining;
        let caster = self
            .operation_store
            .casts
            .get(operation)
            .expect("live cast")
            .caster;
        let allowed = if record.trigger.weapon().is_some() {
            self.weapon_start_condition_allowed(operation, &mut budget)
        } else {
            self.ability_start_conditions_checked(
                record.ability,
                Event {
                    bucket: None,
                    subject: caster.target(),
                    source: caster.entity(),
                    caster_house: Some(record.initiator_house),
                    target: None,
                    target_cell: None,
                    target_surface: None,
                    depth: 0,
                    sequence_parent: None,
                },
                &mut budget,
            )
        };
        self.area_work_remaining = budget;
        match allowed {
            Ok(true) => {}
            Ok(false) => {
                if record.trigger.weapon().is_some() {
                    self.cancel_weapon_operation(operation);
                } else {
                    self.finish_session_cast(operation, false, true);
                }
                return false;
            }
            Err(()) => {
                self.set_cast_ready(operation, self.frame.saturating_add(1));
                return false;
            }
        }
        let def = &self.rules.abilities[record.ability.0 as usize];
        let operation_scope = def.cost_scope == engine_schema::CostScope::Operation;
        let already_paid = operation_scope
            && record
                .payment
                .is_some_and(|payment| record.funded_units() >= payment.units);
        let upfront = record
            .payment
            .filter(|p| !already_paid && p.mode == engine_schema::CostMode::Prepay);
        if let Some(payment) = upfront
            && let Some(gap) = self.funding_gap(record, 0, payment.units)
        {
            self.operation_store.block_funds(operation, gap);
            self.abilities
                .reject(AbilityDiagnosticKind::InsufficientFunds);
            return false;
        }
        let def = &self.rules.abilities[record.ability.0 as usize];
        let defer_upfront = record.trigger.weapon().is_some() && def.instant_operation();
        if !defer_upfront && let Some(basis) = upfront {
            self.debit_installments(record, 0, basis.units);
        }
        let duration = self.rules.abilities[record.ability.0 as usize]
            .charge_time
            .unwrap_or(0) as u64;
        let rate = self.ability_charge_rate(caster, record.ability);
        let current = self.operation_store.record_mut(operation);
        current.next_shot_due = None;
        current.paid = if defer_upfront || already_paid {
            0
        } else {
            upfront.map_or(0, |p| p.units)
        };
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

    pub(super) fn advance_channel<const TRACE: bool>(
        &mut self,
        handle: OperationHandle,
        channel: engine_schema::SustainDef,
        derived: &mut usize,
        fused: &mut bool,
    ) -> CastProgress {
        let mut budget = self.area_work_remaining;
        let pulse = self.channel_pulse(handle, channel, &mut budget);
        self.area_work_remaining = budget;
        match pulse {
            Ok(Some(event)) => {
                self.drain::<TRACE>(event, &[], derived, fused);
                if let Some(session) = self.operation_store.casts.get(handle) {
                    if event.target.is_some_and(|t| self.is_alive_slot(t)) && !session.invalidated {
                        self.set_cast_ready(
                            handle,
                            self.frame.saturating_add(u64::from(channel.period)),
                        );
                    } else {
                        self.finish_session_cast(handle, true, false);
                    }
                }
            }
            Ok(None) => self.cancel_weapon_operation(handle),
            Err(()) => {
                self.abilities.reject(AbilityDiagnosticKind::CaptureBudget);
                return CastProgress::Deferred;
            }
        }
        CastProgress::Settled
    }
    pub(super) fn complete_shot(&mut self, operation: OperationHandle) {
        let Some(record) = self.operation_store.get(operation).copied() else {
            return;
        };
        let Some(session) = self.operation_store.casts.get(operation) else {
            return;
        };
        let invalidated = session.invalidated || !session.caster.live(self);
        if !invalidated && let Some(channel) = self.channel_for(operation) {
            self.set_cast_ready(
                operation,
                self.frame.saturating_add(u64::from(channel.period)),
            );
            return;
        }
        if record.burst_remaining <= 1 {
            self.finish_session_cast(operation, true, false);
            return;
        }
        if invalidated {
            if record.trigger.weapon().is_some() {
                self.cancel_weapon_operation(operation);
            } else {
                self.finish_session_cast(operation, false, false);
            }
            return;
        }
        let delay = self.rules.abilities[record.ability.0 as usize].burst_delay;
        let operation_scope = self.rules.abilities[record.ability.0 as usize].cost_scope
            == engine_schema::CostScope::Operation;
        let due = self.frame.saturating_add(u64::from(delay));
        let current = self.operation_store.record_mut(operation);
        current.burst_remaining -= 1;
        current.next_shot_due = Some(due);
        if operation_scope {
            current.operation_paid = current.funded_units();
        }
        current.paid = 0;
        current.refund_committed = false;
        current.charge_complete = true;
        current.charge_due = None;
        self.change_reserved_products(record.initiator_house, record.ability, -1);
        self.set_cast_capture(operation, Vec::new())
            .expect("empty capture fits");
        let session = self
            .operation_store
            .casts
            .get_mut(operation)
            .expect("live weapon cast");
        session.stage = 0;
        session.attempt = 0;
        session.selection = None;
        session.previous_target = None;
        session.shot_committed = false;
        self.set_cast_ready(operation, due);
    }
}
