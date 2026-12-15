// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// Only the paid release phase follows a change of executor ownership.
    /// Refund arbitration and commit must make precisely the same decision.
    pub(crate) fn transferable_release(&self, operation: OperationHandle) -> Option<SlotHandle> {
        let record = self.operation_store.record(operation);
        let queue = record.queue?;
        if !queue.releasing()
            || !record.charge_complete
            || record.refund_committed
            || !self.rules.abilities[record.ability.0 as usize].transfers_release()
            || self.queued_cast_executing(operation)
        {
            return None;
        }
        queue.factory
    }

    /// Temporarily unlink only this executor's releases. The cast, order ID,
    /// deadline (including exit retries) and global slot stay live throughout.
    pub(crate) fn detach_releases(&mut self, factory: SlotHandle) -> Vec<OperationHandle> {
        let mut retained: Vec<_> = self
            .operation_store
            .casts
            .iter_caster(factory)
            .filter(|&operation| self.transferable_release(operation) == Some(factory))
            .collect();
        retained.sort_unstable();
        for &operation in &retained {
            let queue = operation.queue(&self.operation_store);
            let (removed, lane) = self
                .take_order(queue.lane, queue.id)
                .expect("mounted release");
            debug_assert_eq!(operation, removed);
            self.operation_store.settle_payment(operation);
            self.reschedule_next(lane);
        }
        retained
    }

    pub(crate) fn attach_releases(
        &mut self,
        factory: SlotHandle,
        owner: HouseId,
        mut retained: Vec<OperationHandle>,
    ) {
        retained.sort_unstable_by_key(|op| op.queue(&self.operation_store).id);
        for operation in retained {
            let record = *self.operation_store.record(operation);
            let (key, _, _) = self
                .production_slots(factory, record.ability)
                .expect("same executor supports the same manager");
            // As with an acquired live product, capacity gates new admissions.
            // Never evict the recipient's earlier orders or charge them again.
            let handle = self
                .production
                .registry
                .ensure(key)
                .expect("bounded by live orders");
            let transferred = self.operation_store.record_mut(operation);
            transferred.initiator_house = owner;
            transferred.queue.as_mut().expect("mounted release").lane = handle;
            self.change_reserved_products(record.initiator_house, record.ability, -1);
            self.change_reserved_products(owner, record.ability, 1);
            self.auto_production.wake(record.initiator_house);
            self.append_order(handle, key, factory, operation);
            if record.held {
                self.hold_queued_cast(operation, false);
            }
        }
    }
}
