// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Flat operation records shared by queue entries and target-selection sessions.

mod cast;
mod queue;
mod trigger;

pub(crate) use cast::CastStore;
pub(crate) use queue::{QueueOperation, QueuePhase};
pub(crate) use trigger::{TriggerContext, WeaponTrigger};

use crate::{
    HouseId, SlotHandle, SlotTarget, hash, payer_index::PayerIndex, work_clock::WorkClock,
};
use engine_schema::{AbilityCost, AbilityId, AbilityPayment, CostMode, CounterId};

pub(crate) type RefundCredit = ((PayerAccount, CounterId), i128);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PayerAccount {
    House(HouseId),
    Entity(SlotHandle),
}

impl PayerAccount {
    pub(crate) fn target(self) -> SlotTarget {
        match self {
            Self::House(house) => SlotTarget::House(house),
            Self::Entity(entity) => SlotTarget::Entity(entity),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct OperationHandle {
    pub(crate) slot: u32,
    pub(crate) generation: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct OperationRecord {
    pub ability: AbilityId,
    pub initiator_house: HouseId,
    pub trigger: TriggerContext,
    pub payer: Option<PayerAccount>,
    pub queue: Option<QueueOperation>,
    pub payment: Option<AbilityPayment>,
    pub paid: i64,
    pub clock: Option<WorkClock>,
    pub held: bool,
    pub waiting_for_funds: bool,
    pub charge_complete: bool,
    pub charge_due: Option<u64>,
    /// Remaining commits in this operation, including the current shot.
    pub burst_remaining: u16,
    pub next_shot_due: Option<u64>,
    pub refund_committed: bool,
}

impl OperationRecord {
    pub(crate) fn queue_owns_clock(&self) -> bool {
        self.queue.is_some_and(|q| !q.casting())
    }
    pub(crate) fn set_held_and_rate(&mut self, frame: u64, held: bool, rate: i64) {
        self.held = held;
        if let Some(clock) = &mut self.clock {
            clock.change_rate(
                frame,
                if held || self.waiting_for_funds {
                    0
                } else {
                    rate
                },
            );
        }
    }

    pub(crate) fn upfront_cost(payment: Option<AbilityPayment>) -> Option<AbilityCost> {
        payment
            .filter(|p| p.mode == CostMode::Prepay)
            .map(|p| p.cost)
    }

    pub(crate) fn new(
        ability: AbilityId,
        initiator_house: HouseId,
        payer: Option<PayerAccount>,
        payment: Option<AbilityPayment>,
        clock: Option<WorkClock>,
    ) -> Self {
        Self {
            ability,
            initiator_house,
            trigger: TriggerContext::Manual,
            payer,
            queue: None,
            payment,
            paid: Self::upfront_cost(payment).map_or(0, |cost| cost.amount),
            clock,
            held: false,
            waiting_for_funds: false,
            charge_complete: false,
            charge_due: None,
            burst_remaining: 1,
            next_shot_due: None,
            refund_committed: false,
        }
    }

    pub(crate) fn refund_credit(self) -> Option<RefundCredit> {
        if self.refund_committed || self.paid <= 0 {
            return None;
        }
        self.payment
            .map(|p| p.cost)
            .zip(self.payer)
            .map(|(cost, payer)| ((payer, cost.counter), i128::from(self.paid)))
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
    pub(crate) casts: CastStore,
    pub(crate) admission_work: [usize; crate::MAX_PLAYERS as usize],
    payers: PayerIndex,
}

impl OperationStore {
    pub(crate) fn new(counter_count: usize) -> Self {
        Self {
            payers: PayerIndex::new(counter_count),
            ..Self::default()
        }
    }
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
        let handle = OperationHandle {
            slot: index,
            generation: slot.generation,
        };
        self.payers.register(handle, record.payer);
        handle
    }

    pub fn get(&self, handle: OperationHandle) -> Option<&OperationRecord> {
        let slot = self.slots.get(handle.slot as usize)?;
        (slot.generation == handle.generation)
            .then_some(slot.record.as_ref())
            .flatten()
    }

    pub(crate) fn handle_at(&self, index: usize) -> Option<OperationHandle> {
        let slot = self.slots.get(index)?;
        slot.record.as_ref()?;
        Some(OperationHandle {
            slot: u32::try_from(index).ok()?,
            generation: slot.generation,
        })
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

    pub fn release(&mut self, handle: OperationHandle) -> Option<OperationRecord> {
        let slot = &self.slots[handle.slot as usize];
        assert_eq!(slot.generation, handle.generation);
        assert!(slot.record.is_some() && slot.owners > 0);
        if slot.owners == 1 {
            self.payers
                .unregister(handle, slot.record.expect("live operation").payer);
            let cast = self
                .casts
                .remove(handle, slot.record.expect("live operation").ability);
            debug_assert!(cast.is_none());
        }
        let slot = &mut self.slots[handle.slot as usize];
        slot.owners -= 1;
        if slot.owners == 0 {
            let record = slot.record.take();
            if let Some(generation) = slot.generation.checked_add(1) {
                slot.generation = generation;
                self.free.push(handle.slot);
            }
            return record;
        }
        None
    }

    pub(crate) fn block_funds(&mut self, handle: OperationHandle) {
        let record = self.record(handle);
        let (payer, counter) = (
            record.payer.expect("paid operation"),
            record.payment.expect("paid operation").cost.counter,
        );
        self.payers.block(handle, payer, counter);
    }

    pub(crate) fn take_funds(
        &mut self,
        payer: PayerAccount,
        counter: CounterId,
        pending: &mut Vec<OperationHandle>,
    ) {
        self.payers.take_funds(payer, counter, pending);
    }

    pub(crate) fn visit_payer_operations(
        &self,
        entity: SlotHandle,
        visit: impl FnMut(OperationHandle),
    ) {
        self.payers.visit_entity(entity, visit);
    }

    /// A fully paid release changes hands without transferring any right to
    /// debit or refund the old payer, including a factory-local account.
    pub(crate) fn settle_payment(&mut self, handle: OperationHandle) {
        let payer = self.record_mut(handle).payer.take();
        self.payers.unregister(handle, payer);
        let record = self.record_mut(handle);
        record.payment = None;
        record.paid = 0;
    }

    pub(crate) fn detach_entity_payer(&mut self, entity: SlotHandle) {
        let slots = &mut self.slots;
        self.payers.detach_entity(entity, |handle| {
            let slot = &mut slots[handle.slot as usize];
            assert_eq!(slot.generation, handle.generation);
            slot.record
                .as_mut()
                .expect("live payer operation")
                .waiting_for_funds = false;
        });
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
            h.u32(record.initiator_house.0);
            record.trigger.hash(h);
            match record.payer {
                None => h.u8(0),
                Some(PayerAccount::House(house)) => {
                    h.u8(1);
                    h.u32(house.0);
                }
                Some(PayerAccount::Entity(entity)) => {
                    h.u8(2);
                    h.u32(entity.slot);
                    h.u32(entity.generation);
                }
            }
            if let Some(queue) = record.queue {
                h.u8(1);
                h.u64(queue.id.0);
                if let Some(factory) = queue.factory {
                    h.u8(1);
                    h.u32(factory.slot);
                    h.u32(factory.generation);
                } else {
                    h.u8(0);
                }
                match queue.phase {
                    QueuePhase::Charging => h.u8(0),
                    QueuePhase::AwaitExecutor(due) => {
                        h.u8(1);
                        h.u64(due);
                    }
                    QueuePhase::Casting => h.u8(2),
                    QueuePhase::WaitingExit => h.u8(3),
                    QueuePhase::Releasing(time) => {
                        h.u8(4);
                        h.u64(time);
                    }
                }
                h.u32(queue.lane.slot);
                h.u32(queue.lane.generation);
            } else {
                h.u8(0);
            }
            if let Some(payment) = record.payment {
                h.u8(1);
                h.u32(payment.cost.counter.0);
                h.i64(payment.cost.amount);
                h.u8(match payment.mode {
                    CostMode::Prepay => 0,
                    CostMode::DuringCharge => 1,
                    CostMode::PayOnCast => 2,
                });
            } else {
                h.u8(0);
            }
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
            h.u32(u32::from(record.burst_remaining));
            h.u64(record.next_shot_due.unwrap_or(u64::MAX));
            h.u8(record.refund_committed as u8);
        }
        h.u64(self.free.len() as u64);
        for &slot in &self.free {
            h.u32(slot);
        }
        self.casts.hash(h);
    }
}
