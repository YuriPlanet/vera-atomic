// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::operation_store::{OperationHandle, OperationRecord};
use crate::slot_deadline::{DirectSlot, SlotDeadline, SlotDeadlineHeap};
use crate::storage::BitSet;
use crate::work_clock::WORK_PER_FRAME;
use crate::*;
use engine_schema::CostMode;

pub(crate) enum InstallmentResult {
    Settled,
    InsufficientFunds,
}

impl OperationRecord {
    pub(crate) fn outstanding_installments(&self) -> Option<engine_schema::AbilityCost> {
        self.payment
            .filter(|p| p.mode == CostMode::DuringCharge && self.paid < p.cost.amount)
            .map(|p| p.cost)
    }

    pub(crate) fn next_charge_work(&self) -> u128 {
        let clock = self.clock.expect("operation clock");
        if let Some(cost) = self.outstanding_installments() {
            return clock.next_payment_work(cost.amount, self.paid);
        }
        clock.duration_units()
    }
}

pub(crate) struct ChargeSchedule<T: SlotDeadline> {
    frequent: BitSet,
    frequent_count: usize,
    frequent_owners: Vec<Option<T::Owner>>,
    deadlines: SlotDeadlineHeap<T>,
    batch: Vec<T>,
}

impl<T: SlotDeadline> Default for ChargeSchedule<T> {
    fn default() -> Self {
        Self {
            frequent: BitSet::default(),
            frequent_count: 0,
            frequent_owners: Vec::new(),
            deadlines: SlotDeadlineHeap::default(),
            batch: Vec::new(),
        }
    }
}

impl<T: SlotDeadline> ChargeSchedule<T> {
    pub(crate) fn len(&self) -> usize {
        self.frequent_count + self.deadlines.len()
    }

    pub(crate) fn remove_by<K: Ord>(&mut self, owner: T::Owner, key: impl Fn(T) -> K) {
        let slot = owner.slot();
        if self.frequent_owners.get(slot).copied().flatten() == Some(owner) {
            self.frequent_owners[slot] = None;
            self.frequent.set(slot, false);
            self.frequent_count -= 1;
        }
        self.deadlines.remove_by(owner, key);
    }

    pub(crate) fn set_due_by<K: Ord>(
        &mut self,
        ready: T,
        due: u64,
        frame: u64,
        key: impl Fn(T) -> K,
    ) {
        let owner = ready.owner();
        self.remove_by(owner, &key);
        if due <= frame.saturating_add(1) {
            let slot = owner.slot();
            if self.frequent_owners.len() <= slot {
                self.frequent_owners.resize(slot + 1, None);
            }
            assert!(self.frequent_owners[slot].is_none());
            self.frequent_owners[slot] = Some(owner);
            self.frequent.set(slot, true);
            self.frequent_count += 1;
        } else {
            self.deadlines.set_by(ready, key);
        }
    }

    pub(crate) fn collect_due_by<K: Ord>(
        &mut self,
        frame: u64,
        due_for_slot: impl Fn(usize) -> Option<T>,
        due: impl Fn(T) -> u64,
        key: impl Fn(T) -> K,
    ) -> Vec<T> {
        let mut batch = std::mem::take(&mut self.batch);
        while let Some(ready) = self.deadlines.pop_due_by(frame, &due, &key) {
            batch.push(ready);
        }
        for slot in self.frequent.iter_from(0) {
            if let Some(ready) = due_for_slot(slot)
                && self.frequent_owners[slot] == Some(ready.owner())
                && due(ready) <= frame
            {
                batch.push(ready);
            }
        }
        batch.sort_unstable_by_key(|&item| key(item));
        batch
    }

    pub(crate) fn reuse_batch(&mut self, batch: Vec<T>) {
        self.batch = batch;
    }
}

impl Sim {
    pub(crate) fn settle_operation_installment(
        &mut self,
        operation: OperationHandle,
    ) -> InstallmentResult {
        let record = *self.operation_store.record(operation);
        let Some(cost) = record.outstanding_installments() else {
            return InstallmentResult::Settled;
        };
        let clock = record.clock.expect("operation clock");
        let installment = clock.payment_due(self.frame, cost.amount, record.paid);
        if installment <= 0 {
            return InstallmentResult::Settled;
        }
        let payer = record.payer.expect("paid operation payer");
        if !self.operation_payment_allowed(
            Some(payer),
            engine_schema::AbilityCost {
                counter: cost.counter,
                amount: installment,
            },
        ) {
            let payable = record.next_charge_work().saturating_sub(WORK_PER_FRAME);
            let current = self.operation_store.record_mut(operation);
            current
                .clock
                .as_mut()
                .expect("operation clock")
                .pause_at(self.frame, payable);
            current.waiting_for_funds = true;
            self.operation_store.block_funds(operation);
            return InstallmentResult::InsufficientFunds;
        }
        if let Some(event) = self.operation_debit(payer, cost.counter, installment) {
            self.operation_counter_events.push(event);
        }
        self.operation_store.record_mut(operation).paid += installment;
        InstallmentResult::Settled
    }
}
