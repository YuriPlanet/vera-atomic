// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A watch follows one admitted operation, not a producer or a product type.
//! No ownership in the operation arena and no fee, queue or cooldown of its own.

use super::WatchHandle;
use crate::{
    EventId, HouseId, Sim, SlotHandle, hash::Fnv, operation_store::OperationHandle,
    storage::DenseSparseSet,
};
use engine_schema::{EventKind, ReceiptStage, Rules, WatchUntil};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Notice {
    pub(crate) watch: WatchHandle,
    pub(crate) origin: EventId,
    pub(crate) house: HouseId,
    pub(crate) stage: ReceiptStage,
    pub(crate) source: Option<SlotHandle>,
    pub(crate) child: Option<SlotHandle>,
}

#[derive(Clone, Copy)]
pub(super) struct Binding {
    pub(super) operation: OperationHandle,
    pub(super) notice: Notice,
}

#[derive(Default)]
pub(crate) struct Receipts {
    links: DenseSparseSet<Binding>,
    pending: Vec<Binding>,
}

impl Receipts {
    pub(crate) fn len(&self) -> usize {
        self.pending.len()
    }

    pub(super) fn accepted_since(&self, start: usize, watch: WatchHandle) -> bool {
        self.pending[start..]
            .iter()
            .any(|b| b.notice.watch == watch && b.notice.stage == ReceiptStage::Accepted)
    }

    pub(super) fn take(&mut self) -> Vec<Binding> {
        std::mem::take(&mut self.pending)
    }

    pub(crate) fn accept(
        &mut self,
        operation: OperationHandle,
        watch: WatchHandle,
        origin: EventId,
        house: HouseId,
        source: Option<SlotHandle>,
    ) {
        debug_assert!(self.links.get(operation.slot).is_none());
        let notice = Notice {
            watch,
            origin,
            house,
            stage: ReceiptStage::Accepted,
            source,
            child: None,
        };
        self.links
            .insert(operation.slot, Binding { operation, notice });
        self.pending.push(Binding { operation, notice });
    }

    fn binding(&mut self, operation: OperationHandle) -> Option<&mut Binding> {
        self.links
            .get_mut(operation.slot)
            .filter(|b| b.operation == operation)
    }

    // A shared queue may promote the order on another eligible factory.
    pub(crate) fn executor(&mut self, operation: OperationHandle, factory: SlotHandle) {
        if let Some(binding) = self.binding(operation) {
            binding.notice.source = Some(factory);
        }
    }

    pub(crate) fn committed(&mut self, operation: OperationHandle, rules: &Rules) {
        let Some(binding) = self.binding(operation) else {
            return;
        };
        if binding.notice.stage == ReceiptStage::Committed {
            return;
        }
        binding.notice.stage = ReceiptStage::Committed;
        let notice = binding.notice;
        let EventKind::Watch(def) = rules.rules()[notice.origin.0 as usize].event else {
            unreachable!("only watch roots can bind an operation")
        };
        if def.until == WatchUntil::Committed {
            self.links.remove(operation.slot);
        }
        self.pending.push(Binding { operation, notice });
    }

    fn finish(
        &mut self,
        operation: OperationHandle,
        stage: ReceiptStage,
        child: Option<SlotHandle>,
    ) {
        let Some(binding) = self.binding(operation) else {
            return;
        };
        let notice = Notice {
            stage,
            child,
            ..binding.notice
        };
        self.links.remove(operation.slot);
        self.pending.push(Binding { operation, notice });
    }

    pub(crate) fn released(&mut self, operation: OperationHandle, child: SlotHandle) {
        self.finish(operation, ReceiptStage::Released, Some(child));
    }

    pub(crate) fn cancelled(&mut self, operation: OperationHandle) {
        self.finish(operation, ReceiptStage::Cancelled, None);
    }

    // Last arena owner is gone without the requested evidence. Includes failed
    // execution, loss of caster and invalidation during a multi-step cast.
    pub(crate) fn retired(&mut self, operation: OperationHandle) {
        self.finish(operation, ReceiptStage::Failed, None);
    }

    pub(crate) fn hash(&self, h: &mut Fnv) {
        // Dense order changes under swap_remove. Hash only live slots in
        // ascending order and then pending facts in actual commit order.
        h.u64(self.links.values.len() as u64);
        if !self.links.values.is_empty() {
            for page in self.links.sparse.iter().flatten() {
                for &index in page.iter().filter(|&&i| i != u32::MAX) {
                    let binding = &self.links.values[index as usize];
                    h.u32(binding.operation.slot);
                    h.u32(binding.operation.generation);
                    binding.notice.hash(h);
                }
            }
        }
        h.u64(self.pending.len() as u64);
        for b in &self.pending {
            h.u32(b.operation.slot);
            h.u32(b.operation.generation);
            b.notice.hash(h);
        }
    }
}

impl Notice {
    fn hash(self, h: &mut Fnv) {
        h.u32(self.watch.slot);
        h.u32(self.watch.generation);
        h.u32(self.origin.0);
        h.u32(self.house.0);
        h.u8(match self.stage {
            ReceiptStage::Accepted => 0,
            ReceiptStage::Committed => 1,
            ReceiptStage::Released => 2,
            ReceiptStage::Cancelled => 3,
            ReceiptStage::Failed => 4,
            ReceiptStage::Rejected => 5,
        });
        for entity in [self.source, self.child] {
            if let Some(handle) = entity {
                h.u8(1);
                h.u32(handle.slot);
                h.u32(handle.generation);
            } else {
                h.u8(0);
            }
        }
    }
}

impl Sim {
    /// Owner changes can retain paid exits and even the same operation ID.
    /// End the previous beneficiary's watch before transferring such orders.
    /// A charging house order is unaffected by the loss of a candidate factory.
    pub(crate) fn cancel_transferred_receipts(&mut self, actor: SlotHandle) {
        let Some(watches) = self.watches.as_ref() else {
            return;
        };
        if watches.receipts.links.values.is_empty() {
            return;
        }
        let mut cancelled = Vec::new();
        let mut visit = |operation: OperationHandle| {
            if watches
                .receipts
                .links
                .get(operation.slot)
                .is_some_and(|b| b.operation == operation)
                && !self.operation_committing(operation)
            {
                cancelled.push(operation);
            }
        };
        self.visit_local_orders(actor, &mut visit);
        self.operation_store
            .visit_payer_operations(actor, &mut visit);
        self.operation_store
            .casts
            .iter_caster(actor)
            .for_each(visit);
        cancelled.sort_unstable();
        cancelled.dedup();
        let receipts = &mut self.watches.as_mut().expect("watch enabled").receipts;
        for operation in cancelled {
            receipts.cancelled(operation);
        }
    }
}
