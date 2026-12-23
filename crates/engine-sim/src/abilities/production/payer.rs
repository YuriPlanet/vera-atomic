// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// Invalidate only operations tied to this payer generation. A shared lane
    /// is filtered and rescheduled once even when it contains many such orders.
    pub(crate) fn cancel_payer_queued_operations(
        &mut self,
        entity: SlotHandle,
        refund: bool,
        retiring: &[SlotHandle],
    ) {
        let mut affected = Vec::new();
        self.operation_store
            .visit_payer_operations(entity, |operation| {
                if let Some(queue) = self.operation_store.record(operation).queue
                    && !self.operation_committing(operation)
                {
                    affected.push((queue.lane, operation));
                }
            });
        affected.sort_unstable();
        affected.dedup();
        let mut refunds = Vec::new();
        for group in affected.chunk_by(|a, b| a.0 == b.0) {
            let handle = group[0].0;
            if self.production.registry.key(handle).is_none() {
                continue;
            }
            let index = handle.slot as usize;
            let Some(mut lane) = self.production.lanes.get_mut(index).and_then(Option::take) else {
                continue;
            };
            self.unschedule_production_lane(&lane);
            let mut removed = Vec::new();
            lane.orders.retain(|&operation| {
                if group
                    .binary_search_by_key(&operation, |entry| entry.1)
                    .is_ok()
                {
                    removed.push(operation);
                    false
                } else {
                    true
                }
            });
            let mut freed = [0usize; MAX_PLAYERS as usize];
            for operation in removed {
                let record = *self.operation_store.record(operation);
                if record.queue.is_some_and(|queue| queue.casting()) {
                    self.cancel_queued_cast(operation);
                }
                if refund {
                    refunds.extend(self.operation_refund_credits(record, retiring));
                }
                if let Some(record) = self.operation_store.get_mut(operation) {
                    record.refund_committed = true;
                }
                freed[record.initiator_house.0 as usize] += 1;
                self.release_queue_owner(operation);
            }
            for (house, count) in freed.into_iter().enumerate() {
                if count != 0 {
                    self.release_production_capacity(HouseId(house as u32), count);
                }
            }
            self.reschedule_next(lane);
        }
        self.credit_operation_refunds(&mut refunds);
    }
}
