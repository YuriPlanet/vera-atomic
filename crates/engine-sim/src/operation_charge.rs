// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::abilities::Ready;
use crate::operation_store::{OperationHandle, OperationRecord};
use crate::slot_deadline::SlotDeadlineHeap;
use crate::storage::BitSet;
use crate::work_clock::WORK_PER_FRAME;
use crate::*;
use engine_schema::CostMode;

pub(crate) enum InstallmentResult {
    Settled,
    InsufficientFunds { house: HouseId, counter: CounterId },
}

impl OperationRecord {
    pub(crate) fn next_charge_work(&self) -> u128 {
        let clock = self.clock.expect("operation clock");
        if let Some(cost) = self.cost
            && self.mode == CostMode::DuringCharge
            && self.paid < cost.amount
        {
            return clock.next_payment_work(cost.amount, self.paid);
        }
        clock.duration_units()
    }
}

type ChargeFunds = ((HouseId, CounterId), Vec<SlotHandle>);

#[derive(Default)]
pub(crate) struct ChargeSchedule {
    frequent: BitSet,
    frequent_count: usize,
    deadlines: SlotDeadlineHeap<Ready>,
    funds: Vec<ChargeFunds>,
    batch: Vec<Ready>,
}

impl ChargeSchedule {
    pub(super) fn len(&self) -> usize {
        self.frequent_count + self.deadlines.len()
    }

    pub(crate) fn remove(&mut self, caster: SlotHandle) {
        let slot = caster.slot as usize;
        if self.frequent.contains(slot) {
            self.frequent.set(slot, false);
            self.frequent_count -= 1;
        }
        self.deadlines.remove(caster);
    }

    pub(crate) fn block(&mut self, key: (HouseId, CounterId), caster: SlotHandle) {
        let row = match self.funds.binary_search_by_key(&key, |entry| entry.0) {
            Ok(row) => &mut self.funds[row].1,
            Err(index) => {
                self.funds.insert(index, (key, Vec::new()));
                &mut self.funds[index].1
            }
        };
        if let Err(index) = row.binary_search(&caster) {
            row.insert(index, caster);
        }
    }

    pub(crate) fn unblock(&mut self, key: (HouseId, CounterId), caster: SlotHandle) {
        let Ok(index) = self.funds.binary_search_by_key(&key, |entry| entry.0) else {
            return;
        };
        let row = &mut self.funds[index].1;
        if let Ok(index) = row.binary_search(&caster) {
            row.remove(index);
        }
        if row.is_empty() {
            self.funds.remove(index);
        }
    }

    pub(crate) fn set_due(&mut self, ready: Ready, frame: u64) {
        self.remove(ready.caster);
        if ready.due <= frame.saturating_add(1) {
            self.frequent.set(ready.caster.slot as usize, true);
            self.frequent_count += 1;
        } else {
            self.deadlines.set(ready);
        }
    }

    pub(crate) fn take_funds(&mut self, key: (HouseId, CounterId)) -> Vec<SlotHandle> {
        match self.funds.binary_search_by_key(&key, |entry| entry.0) {
            Ok(index) => self.funds.remove(index).1,
            Err(_) => Vec::new(),
        }
    }

    pub(crate) fn collect_due(
        &mut self,
        frame: u64,
        due_for_slot: impl Fn(usize) -> Option<Ready>,
    ) -> Vec<Ready> {
        let mut batch = std::mem::take(&mut self.batch);
        while let Some(ready) = self.deadlines.pop_due(frame) {
            batch.push(ready);
        }
        for slot in self.frequent.iter_from(0) {
            if let Some(ready) = due_for_slot(slot)
                && ready.due <= frame
            {
                batch.push(ready);
            }
        }
        batch.sort_unstable();
        batch
    }

    pub(crate) fn reuse_batch(&mut self, batch: Vec<Ready>) {
        self.batch = batch;
    }
}

impl Sim {
    pub(crate) fn settle_operation_installment(
        &mut self,
        operation: OperationHandle,
    ) -> InstallmentResult {
        let record = *self.operation_store.record(operation);
        let Some(cost) = record
            .cost
            .filter(|_| record.mode == CostMode::DuringCharge)
        else {
            return InstallmentResult::Settled;
        };
        let clock = record.clock.expect("operation clock");
        let installment = clock.payment_due(self.frame, cost.amount, record.paid);
        if installment <= 0 {
            return InstallmentResult::Settled;
        }
        if !self.operation_can_pay(record.payer, cost.counter, installment) {
            let payable = record.next_charge_work().saturating_sub(WORK_PER_FRAME);
            let current = self.operation_store.record_mut(operation);
            current
                .clock
                .as_mut()
                .expect("operation clock")
                .pause_at(self.frame, payable);
            current.waiting_for_funds = true;
            return InstallmentResult::InsufficientFunds {
                house: record.payer,
                counter: cost.counter,
            };
        }
        if self.operation_write_counter(record.payer, cost.counter, -installment) {
            self.operation_counter_events.push(Event::counter(
                SlotTarget::House(record.payer),
                cost.counter,
                0,
            ));
        }
        self.operation_store.record_mut(operation).paid += installment;
        InstallmentResult::Settled
    }

    pub(crate) fn operation_can_pay(
        &self,
        house: HouseId,
        counter: CounterId,
        amount: i64,
    ) -> bool {
        let Some(old) = self.counter_slot(SlotTarget::House(house), counter) else {
            return false;
        };
        i128::from(old) - i128::from(amount)
            >= i128::from(self.rules.counters()[counter.0 as usize].min)
    }

    pub(crate) fn operation_write_counter(
        &mut self,
        house: HouseId,
        counter: CounterId,
        delta: i64,
    ) -> bool {
        self.add_counter(SlotTarget::House(house), counter, delta)
    }
}
