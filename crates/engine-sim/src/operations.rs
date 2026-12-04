// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::operation_store::{OperationHandle, OperationRecord, RefundCredit};
use crate::work_clock::WorkClock;
use engine_schema::{AbilityCost, AbilityId};

#[derive(Clone, Copy)]
pub(crate) enum AdmissionOrder {
    PaymentFirst,
    ConditionFirst,
}

pub(crate) struct OperationAdmission {
    pub(crate) ability: AbilityId,
    pub(crate) event: Event,
    pub(crate) payment: Option<(Option<SlotTarget>, AbilityCost)>,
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
    pub(crate) fn operation_payment_allowed(
        &self,
        payer: Option<SlotTarget>,
        cost: AbilityCost,
    ) -> bool {
        let Some(value) = payer.and_then(|payer| self.counter_slot(payer, cost.counter)) else {
            return false;
        };
        i128::from(value) - i128::from(cost.amount)
            >= i128::from(self.rules.counters()[cost.counter.0 as usize].min)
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
        payer: HouseId,
        clock: Option<WorkClock>,
    ) -> OperationHandle {
        let def = &self.rules.abilities[ability.0 as usize];
        self.operation_store.insert(OperationRecord::new(
            ability,
            payer,
            def.cost,
            def.cost_mode.unwrap_or(engine_schema::CostMode::Prepay),
            clock,
        ))
    }

    /// Apply credits at the caller's existing lifecycle boundary, coalescing by
    /// payer and counter before clamping and publishing counter-change events.
    pub(super) fn credit_operation_refund(&mut self, record: OperationRecord) {
        if let Some((key, amount)) = record.refund_credit() {
            self.credit_refund(key, amount);
        }
    }

    pub(super) fn credit_operation_refunds(&mut self, refunds: &mut [RefundCredit]) {
        refunds.sort_unstable_by_key(|entry| entry.0);
        let mut index = 0;
        while index < refunds.len() {
            let ((house, counter), mut amount) = refunds[index];
            index += 1;
            while index < refunds.len() && refunds[index].0 == (house, counter) {
                amount += refunds[index].1;
                index += 1;
            }
            self.credit_refund((house, counter), amount);
        }
    }

    fn credit_refund(&mut self, (house, counter): (HouseId, CounterId), amount: i128) {
        let target = SlotTarget::House(house);
        if let Some(value) = self.counter_candidate(target, counter, amount) {
            self.set_counter(target, counter, value);
            self.operation_counter_events
                .push(Event::counter(target, counter, 0));
        }
    }

    /// Mark exactly the generations whose refunds were authorized by preflight.
    pub(super) fn mark_operation_refunds(&mut self, handles: &[OperationHandle]) {
        for &handle in handles {
            self.operation_store.record_mut(handle).refund_committed = true;
        }
    }

    pub(super) fn cancel_operation<const TRACE: bool>(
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

    pub(super) fn suspend_entity_operations(&mut self, entity: SlotHandle) {
        self.unmount_house_factory(entity);
        self.pause_factory_production(entity);
        self.suspend_ability(entity);
        self.cancel_gather(&[entity]);
    }

    pub(super) fn resume_entity_operations(&mut self, entity: SlotHandle) {
        if let (Some(template), Some(house)) = (self.template_slot(entity), self.owner_slot(entity))
        {
            self.mount_house_factory(entity, template, house);
            self.mount_route_cycle(entity, template);
        }
        self.resume_factory_production(entity);
        self.resume_ability(entity);
    }

    pub(super) fn retire_entity_operations(&mut self, entity: SlotHandle, refund: bool) {
        self.cancel_gather(&[entity]);
        self.unmount_house_factory(entity);
        self.remove_factory_production(entity, refund);
        self.remove_ability_entity(entity);
    }

    pub(super) fn drain_operation_counters<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        let mut batch = std::mem::take(&mut self.operation_counter_events);
        while !batch.is_empty() && !*fused {
            for event in batch.drain(..) {
                if *fused {
                    break;
                }
                self.drain::<TRACE>(event, &[], derived, fused);
                self.settle_effects::<TRACE>(derived, fused);
            }
            std::mem::swap(&mut batch, &mut self.operation_counter_events);
        }
        self.operation_counter_events.clear();
        if batch.capacity() > self.operation_counter_events.capacity() {
            batch.clear();
            self.operation_counter_events = batch;
        }
    }

    pub(super) fn operation_speed_changed(&mut self, entity: SlotHandle) {
        self.ability_speed_changed(entity);
        self.production_speed_changed(entity);
    }
}
