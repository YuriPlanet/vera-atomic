// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{OperationHandle, OperationStore, PayerAccount};
use crate::production::{LaneHandle, ProductionOrderId, ProductionOrderSnapshot};
use crate::{ScopeTarget, Sim, SlotHandle};

/// An order has one scheduler at a time. After promotion, only the cast
/// session owns deadlines, including any retries for a blocked exit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum QueuePhase {
    Charging,
    AwaitExecutor(u64),
    /// Absolute deadline while running, ticks remaining while held.
    Releasing(u64),
    Casting,
    WaitingExit,
}

impl QueueOperation {
    pub(crate) fn releasing(self) -> bool {
        matches!(
            self.phase,
            QueuePhase::Releasing(_) | QueuePhase::WaitingExit
        )
    }

    pub(crate) fn casting(self) -> bool {
        self.releasing() || self.phase == QueuePhase::Casting
    }
}

/// Queue-specific state belongs to the same record as payment and charge state.
#[derive(Clone, Copy)]
pub(crate) struct QueueOperation {
    pub(crate) id: ProductionOrderId,
    /// Factory handoff is mutable; weapon executors come from the trigger.
    pub(crate) factory: Option<SlotHandle>,
    pub(crate) phase: QueuePhase,
    pub(crate) lane: LaneHandle,
}

impl OperationHandle {
    pub(crate) fn executor(self, store: &OperationStore) -> SlotHandle {
        let record = store.record(self);
        record.trigger.weapon().map_or_else(
            || {
                record
                    .queue
                    .expect("queued operation")
                    .factory
                    .expect("factory executor")
            },
            |weapon| weapon.shooter,
        )
    }

    pub(crate) fn queue(self, store: &OperationStore) -> QueueOperation {
        store.record(self).queue.expect("queued operation")
    }

    pub(crate) fn due(self, store: &OperationStore) -> Option<u64> {
        let record = store.record(self);
        if !record.queue_owns_clock() {
            return None;
        }
        if record.outstanding_installments().is_some() {
            return None;
        }
        self.deadline(store)
    }

    fn deadline(self, store: &OperationStore) -> Option<u64> {
        let record = store.record(self);
        if record.held || record.waiting_on.is_some() {
            return None;
        }
        match self.queue(store).phase {
            QueuePhase::AwaitExecutor(due) => Some(due),
            QueuePhase::Releasing(_) | QueuePhase::Casting | QueuePhase::WaitingExit
                if record.charge_complete =>
            {
                store.casts.get(self)?.ready_due
            }
            _ => {
                let clock = record.clock?;
                clock.deadline(clock.duration_units())
            }
        }
    }

    pub(crate) fn charge_due(
        self,
        store: &OperationStore,
        rules: &engine_schema::Rules,
    ) -> Option<u64> {
        let record = store.record(self);
        record.outstanding_installments()?;
        if record.waiting_on.is_some() || record.held || !record.queue_owns_clock() {
            return None;
        }
        let clock = record.clock?;
        clock.deadline(record.next_charge_work(rules))
    }

    pub(crate) fn snapshot(self, sim: &Sim) -> ProductionOrderSnapshot {
        let record = sim.operation_store.record(self);
        let queue = record.queue.expect("queued operation");
        ProductionOrderSnapshot {
            id: queue.id,
            ability: record.ability,
            initiator_house: record.initiator_house,
            payer: record.payer.and_then(|payer| match payer {
                PayerAccount::House(house) => Some(ScopeTarget::House(house)),
                PayerAccount::Entity(entity) => sim.registry.id(entity).map(ScopeTarget::Entity),
            }),
            due_frame: self.deadline(&sim.operation_store),
        }
    }
}
