// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Flat operation records shared by queue entries and target-selection sessions.

use crate::{HouseId, hash, work_clock::WorkClock};
use engine_schema::{AbilityCost, AbilityId, CostMode, CounterId};

pub(crate) type RefundCredit = ((HouseId, CounterId), i128);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct OperationHandle {
    pub(crate) slot: u32,
    pub(crate) generation: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct OperationRecord {
    pub ability: AbilityId,
    pub payer: HouseId,
    pub cost: Option<AbilityCost>,
    pub mode: CostMode,
    pub paid: i64,
    pub clock: Option<WorkClock>,
    pub held: bool,
    pub waiting_for_funds: bool,
    pub charge_complete: bool,
    pub charge_due: Option<u64>,
    pub refund_committed: bool,
}

impl OperationRecord {
    pub(crate) fn upfront_cost(cost: Option<AbilityCost>, mode: CostMode) -> Option<AbilityCost> {
        cost.filter(|_| mode == CostMode::Prepay)
    }

    pub(crate) fn new(
        ability: AbilityId,
        payer: HouseId,
        cost: Option<AbilityCost>,
        mode: CostMode,
        clock: Option<WorkClock>,
    ) -> Self {
        Self {
            ability,
            payer,
            cost,
            mode,
            paid: Self::upfront_cost(cost, mode).map_or(0, |cost| cost.amount),
            clock,
            held: false,
            waiting_for_funds: false,
            charge_complete: false,
            charge_due: None,
            refund_committed: false,
        }
    }

    pub(crate) fn refund_credit(self) -> Option<RefundCredit> {
        if self.refund_committed || self.paid <= 0 {
            return None;
        }
        self.cost
            .map(|cost| ((self.payer, cost.counter), i128::from(self.paid)))
    }
}

struct Slot {
    generation: u32,
    record: Option<OperationRecord>,
    owners: u8,
}

#[derive(Default)]
pub(crate) struct OperationStore {
    slots: Vec<Slot>,
    free: Vec<u32>,
}

impl OperationStore {
    pub fn record(&self, handle: OperationHandle) -> &OperationRecord {
        self.get(handle).expect("live operation")
    }

    pub fn record_mut(&mut self, handle: OperationHandle) -> &mut OperationRecord {
        self.get_mut(handle).expect("live operation")
    }

    pub fn insert(&mut self, record: OperationRecord) -> OperationHandle {
        let index = match self.free.pop() {
            Some(index) => index,
            None => {
                let index = u32::try_from(self.slots.len()).expect("operation arena exhausted");
                self.slots.push(Slot {
                    generation: 0,
                    record: None,
                    owners: 0,
                });
                index
            }
        };
        let slot = &mut self.slots[index as usize];
        slot.record = Some(record);
        slot.owners = 1;
        OperationHandle {
            slot: index,
            generation: slot.generation,
        }
    }

    pub fn get(&self, handle: OperationHandle) -> Option<&OperationRecord> {
        let slot = self.slots.get(handle.slot as usize)?;
        (slot.generation == handle.generation)
            .then_some(slot.record.as_ref())
            .flatten()
    }

    pub fn get_mut(&mut self, handle: OperationHandle) -> Option<&mut OperationRecord> {
        let slot = self.slots.get_mut(handle.slot as usize)?;
        (slot.generation == handle.generation)
            .then_some(slot.record.as_mut())
            .flatten()
    }

    pub fn retain(&mut self, handle: OperationHandle) {
        let slot = &mut self.slots[handle.slot as usize];
        assert_eq!(slot.generation, handle.generation);
        assert!(slot.record.is_some());
        slot.owners = slot
            .owners
            .checked_add(1)
            .expect("operation owner overflow");
    }

    pub fn release(&mut self, handle: OperationHandle) {
        let slot = &mut self.slots[handle.slot as usize];
        assert_eq!(slot.generation, handle.generation);
        assert!(slot.record.is_some() && slot.owners > 0);
        slot.owners -= 1;
        if slot.owners == 0 {
            slot.record = None;
            if let Some(generation) = slot.generation.checked_add(1) {
                slot.generation = generation;
                self.free.push(handle.slot);
            }
        }
    }

    pub fn hash(&self, h: &mut hash::Fnv) {
        h.u64(self.slots.len() as u64);
        for slot in &self.slots {
            h.u32(slot.generation);
            h.u8(slot.owners);
            let Some(record) = slot.record else {
                h.u8(0);
                continue;
            };
            h.u8(1);
            h.u32(record.ability.0);
            h.u32(record.payer.0);
            if let Some(cost) = record.cost {
                h.u8(1);
                h.u32(cost.counter.0);
                h.i64(cost.amount);
            } else {
                h.u8(0);
            }
            h.u8(match record.mode {
                CostMode::Prepay => 0,
                CostMode::DuringCharge => 1,
                CostMode::PayOnCast => 2,
            });
            h.i64(record.paid);
            if let Some(clock) = record.clock {
                h.u8(1);
                clock.hash(h);
            } else {
                h.u8(0);
            }
            h.u8(record.held as u8);
            h.u8(record.waiting_for_funds as u8);
            h.u8(record.charge_complete as u8);
            h.u64(record.charge_due.unwrap_or(u64::MAX));
            h.u8(record.refund_committed as u8);
        }
        h.u64(self.free.len() as u64);
        for &slot in &self.free {
            h.u32(slot);
        }
    }
}
