// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::operation_store::{OperationHandle, OperationRecord, PayerAccount, RefundCredit};
use crate::work_clock::WorkClock;
use engine_schema::{AbilityCost, AbilityId};

const ADMISSION_WORK_PER_HOUSE: usize = 8192;

#[derive(Clone, Copy)]
pub(crate) enum AdmissionOrder {
    PaymentFirst,
    ConditionFirst,
}

pub(crate) struct OperationAdmission {
    pub(crate) ability: AbilityId,
    pub(crate) event: Event,
    pub(crate) payment: Option<(Option<PayerAccount>, AbilityCost)>,
    pub(crate) payment_work: bool,
    pub(crate) order: AdmissionOrder,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AdmissionResult {
    Allowed,
    InsufficientFunds,
    ConditionDenied,
    WorkLimit,
}

impl Sim {
    pub(crate) fn reset_operation_admission_work(&mut self) {
        self.operation_store
            .admission_work
            .fill(ADMISSION_WORK_PER_HOUSE);
    }

    pub(crate) fn check_request_admission(
        &mut self,
        house: HouseId,
        caster: SlotHandle,
        ability: AbilityId,
        target: Option<SlotHandle>,
        payment: Option<(Option<PayerAccount>, AbilityCost)>,
        order: AdmissionOrder,
    ) -> AdmissionResult {
        let mut budget = self.operation_store.admission_work[house.0 as usize];
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(caster),
            source: Some(caster),
            caster_house: Some(house),
            target,
            target_cell: None,
            depth: 0,
            sequence_parent: None,
        };
        let result = self.check_operation_admission(
            OperationAdmission {
                ability,
                event,
                payment,
                payment_work: false,
                order,
            },
            &mut budget,
        );
        self.operation_store.admission_work[house.0 as usize] = budget;
        result
    }
    /// Resolve and freeze the cost account while the initiating entity belongs
    /// to the requesting house. Entity counters must be explicitly mounted.
    pub(crate) fn resolve_operation_payer(
        &self,
        source: SlotHandle,
        initiator: HouseId,
        cost: Option<AbilityCost>,
    ) -> Option<Option<PayerAccount>> {
        if self.owner_slot(source) != Some(initiator) {
            return None;
        }
        let Some(cost) = cost else { return Some(None) };
        let def = self.rules.counters().get(cost.counter.0 as usize)?;
        let payer = match def.scope {
            Scope::House => PayerAccount::House(initiator),
            Scope::Entity => {
                let template = self.template_slot(source)?;
                if !self.rules.templates()[template.0 as usize]
                    .counters
                    .contains(&cost.counter)
                {
                    return None;
                }
                PayerAccount::Entity(source)
            }
            _ => return None,
        };
        Some(Some(payer))
    }

    pub(crate) fn resolve_ability_payer(
        &self,
        source: SlotHandle,
        ability: AbilityId,
    ) -> Option<PayerAccount> {
        let house = self.owner_slot(source)?;
        let cost = self.rules.abilities.get(ability.0 as usize)?.cost();
        self.resolve_operation_payer(source, house, cost).flatten()
    }

    pub(crate) fn operation_payment_allowed(
        &self,
        payer: Option<PayerAccount>,
        cost: AbilityCost,
    ) -> bool {
        let Some(value) = payer.and_then(|payer| self.counter_slot(payer.target(), cost.counter))
        else {
            return false;
        };
        self.operation_balance_allows(cost.counter, i128::from(value), cost.amount)
    }

    pub(crate) fn operation_balance_allows(
        &self,
        counter: CounterId,
        balance: i128,
        amount: i64,
    ) -> bool {
        balance - i128::from(amount) >= i128::from(self.rules.counters()[counter.0 as usize].min)
    }

    pub(crate) fn operation_affordable_count(
        &self,
        payer: PayerAccount,
        cost: AbilityCost,
    ) -> usize {
        let Some(balance) = self.counter_slot(payer.target(), cost.counter) else {
            return 0;
        };
        if cost.amount <= 0 {
            return 0;
        }
        let minimum = self.rules.counters()[cost.counter.0 as usize].min;
        usize::try_from(
            (i128::from(balance) - i128::from(minimum)).max(0) / i128::from(cost.amount),
        )
        .unwrap_or(usize::MAX)
    }

    pub(crate) fn check_operation_admission(
        &self,
        request: OperationAdmission,
        budget: &mut usize,
    ) -> AdmissionResult {
        let payment = |budget: &mut usize| {
            if let Some((payer, cost)) = request.payment {
                if request.payment_work && crate::spatial::spend(budget).is_err() {
                    return AdmissionResult::WorkLimit;
                }
                if !self.operation_payment_allowed(payer, cost) {
                    return AdmissionResult::InsufficientFunds;
                }
            }
            AdmissionResult::Allowed
        };
        let condition = |budget: &mut usize| match self.ability_start_conditions_checked(
            request.ability,
            request.event,
            budget,
        ) {
            Ok(true) => AdmissionResult::Allowed,
            Ok(false) => AdmissionResult::ConditionDenied,
            Err(()) => AdmissionResult::WorkLimit,
        };
        let first = match request.order {
            AdmissionOrder::PaymentFirst => payment(budget),
            AdmissionOrder::ConditionFirst => condition(budget),
        };
        if first != AdmissionResult::Allowed {
            return first;
        }
        match request.order {
            AdmissionOrder::PaymentFirst => condition(budget),
            AdmissionOrder::ConditionFirst => payment(budget),
        }
    }

    /// Create the single ledger record shared by queued and active operations.
    pub(crate) fn create_operation(
        &mut self,
        ability: AbilityId,
        initiator_house: HouseId,
        payer: Option<PayerAccount>,
        clock: Option<WorkClock>,
    ) -> OperationHandle {
        let def = &self.rules.abilities[ability.0 as usize];
        let mut record = OperationRecord::new(ability, initiator_house, payer, def.payment, clock);
        record.burst_remaining = def.burst;
        self.change_reserved_products(initiator_house, ability, i32::from(record.burst_remaining));
        self.operation_store.insert(record)
    }

    pub(crate) fn release_operation(&mut self, operation: OperationHandle) {
        // A cast and its lane may release the same operation in either order.
        if let Some(record) = self.operation_store.release(operation) {
            self.change_reserved_products(
                record.initiator_house,
                record.ability,
                -i32::from(record.burst_remaining),
            );
        }
    }

    pub(crate) fn queue_operation_funds(&mut self, payer: PayerAccount, counter: CounterId) {
        self.operation_store
            .take_funds(payer, counter, &mut self.pending_operation_funds);
    }

    /// Wake only after callers return any temporarily borrowed lane to its store.
    pub(crate) fn flush_operation_funds(&mut self) {
        if self.flushing_operation_funds || self.pending_operation_funds.is_empty() {
            return;
        }
        self.flushing_operation_funds = true;
        let mut pending = std::mem::take(&mut self.pending_operation_funds);
        pending.retain(|&handle| {
            self.operation_store
                .get(handle)
                .is_some_and(|record| record.waiting_for_funds)
        });
        self.wake_ability_operations(&pending);
        let deferred = self.wake_production_operations(&pending);
        pending.clear();
        pending.append(&mut self.pending_operation_funds);
        pending.extend(deferred);
        self.pending_operation_funds = pending;
        self.flushing_operation_funds = false;
    }

    /// Apply an immediate debit and return its counter event to the caller,
    /// which owns the event's root or deferred dispatch boundary.
    pub(crate) fn operation_debit(
        &mut self,
        payer: PayerAccount,
        counter: CounterId,
        amount: i64,
    ) -> Option<Event> {
        self.add_counter(payer.target(), counter, -amount)
            .then(|| Event::counter(payer.target(), counter, 0))
    }

    pub(crate) fn operation_refund_credit(
        &self,
        record: OperationRecord,
        retiring: &[SlotHandle],
    ) -> Option<RefundCredit> {
        let credit = record.refund_credit()?;
        if let PayerAccount::Entity(entity) = credit.0.0
            && (!self.is_alive_slot(entity)
                || retiring.binary_search(&entity).is_ok()
                || self.retiring_accounts.binary_search(&entity).is_ok())
        {
            return None;
        }
        Some(credit)
    }

    /// Apply credits at the caller's existing lifecycle boundary, coalescing by
    /// payer and counter before clamping and publishing counter-change events.
    pub(crate) fn credit_operation_refund(
        &mut self,
        record: OperationRecord,
        retiring: &[SlotHandle],
    ) {
        if let Some((key, amount)) = self.operation_refund_credit(record, retiring) {
            self.credit_refund(key, amount);
        }
    }

    pub(crate) fn credit_operation_refunds(&mut self, refunds: &mut [RefundCredit]) {
        refunds.sort_unstable_by_key(|entry| entry.0);
        let mut index = 0;
        while index < refunds.len() {
            let ((payer, counter), mut amount) = refunds[index];
            index += 1;
            while index < refunds.len() && refunds[index].0 == (payer, counter) {
                amount += refunds[index].1;
                index += 1;
            }
            self.credit_refund((payer, counter), amount);
        }
    }

    fn credit_refund(&mut self, (payer, counter): (PayerAccount, CounterId), amount: i128) {
        let target = payer.target();
        if self.counter_slot(target, counter).is_none() {
            return;
        }
        if let Some(value) = self.counter_candidate(target, counter, amount) {
            self.set_counter(target, counter, value);
            self.operation_counter_events
                .push(Event::counter(target, counter, 0));
        }
    }

    /// Mark exactly the generations whose refunds were authorized by preflight.
    pub(crate) fn mark_operation_refunds(&mut self, handles: &[OperationHandle]) {
        for &handle in handles {
            self.operation_store.record_mut(handle).refund_committed = true;
        }
    }

    pub(crate) fn cancel_operation<const TRACE: bool>(
        &mut self,
        house: HouseId,
        operation: OperationId,
    ) {
        match operation {
            OperationId::EntityProduction { entity, order } => {
                self.request_cancel_production(house, entity, order)
            }
            OperationId::HouseProduction { manager, order } => {
                self.request_cancel_house_production(house, manager, order)
            }
            OperationId::EntityCast { entity, cast } => {
                if TRACE {
                    self.trace_entity(
                        Some(entity),
                        RuleTraceEvent::Cancel {
                            house,
                            caster: entity,
                            cast,
                        },
                    );
                }
                self.cancel_active_ability(house, entity, cast);
            }
        }
    }

    pub(crate) fn suspend_entity_operations(&mut self, entity: SlotHandle) {
        self.unmount_house_factory(entity);
        self.pause_factory_production(entity);
        self.suspend_ability(entity);
        self.cancel_gather(&[entity]);
    }

    pub(crate) fn resume_entity_operations(&mut self, entity: SlotHandle) {
        if let (Some(template), Some(house)) = (self.template_slot(entity), self.owner_slot(entity))
        {
            self.mount_house_factory(entity, template, house);
            self.mount_route_cycle(entity, template);
        }
        self.resume_factory_production(entity);
        self.resume_ability(entity);
    }

    pub(crate) fn retire_entity_operations(
        &mut self,
        entity: SlotHandle,
        refund: bool,
        retained: &[OperationHandle],
    ) {
        let retiring = std::mem::take(&mut self.retiring_accounts);
        self.cancel_payer_queued_operations(entity, refund, &retiring);
        self.cancel_payer_cast_operations(entity, refund, &retiring);
        self.retire_weapon_operations(entity, refund, &retiring);
        self.retiring_accounts = retiring;
        self.cancel_gather(&[entity]);
        self.unmount_house_factory(entity);
        self.remove_factory_production(entity, refund);
        self.remove_ability_entity(entity, retained);
    }

    pub(crate) fn drain_operation_counters<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        self.flush_operation_funds();
        let mut batch = std::mem::take(&mut self.operation_counter_events);
        while !batch.is_empty() && !*fused {
            for event in batch.drain(..) {
                if *fused {
                    break;
                }
                self.drain::<TRACE>(event, &[], derived, fused);
                self.settle_effects::<TRACE>(derived, fused);
                self.flush_operation_funds();
            }
            std::mem::swap(&mut batch, &mut self.operation_counter_events);
        }
        self.operation_counter_events.clear();
        if batch.capacity() > self.operation_counter_events.capacity() {
            batch.clear();
            self.operation_counter_events = batch;
        }
    }

    pub(crate) fn operation_speed_changed(&mut self, entity: SlotHandle) {
        self.ability_speed_changed(entity);
        self.production_speed_changed(entity);
    }
}
