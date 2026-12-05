// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{OperationHandle, OperationStore, PayerAccount};
use crate::production::{LaneHandle, ProductionOrderId, ProductionOrderSnapshot};
use crate::{ScopeTarget, Sim, SlotHandle};
use engine_schema::CostMode;

/// Queue-specific state belongs to the same record as payment and charge state.
#[derive(Clone, Copy)]
pub(crate) struct QueueOperation {
    pub(crate) id: ProductionOrderId,
    /// Factory handoff is mutable; weapon executors come from the trigger.
    pub(crate) factory: Option<SlotHandle>,
    pub(crate) casting: bool,
    pub(crate) retry_due: Option<u64>,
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
        let queue = record.queue.expect("queued operation");
        if record.held || queue.casting {
            return None;
        }
        if record.mode == CostMode::DuringCharge
            && record.cost.is_some_and(|cost| record.paid < cost.amount)
        {
            return None;
        }
        queue.retry_due.or_else(|| {
            record
                .clock
                .and_then(|clock| clock.deadline(clock.duration_units()))
        })
    }

    pub(crate) fn charge_due(self, store: &OperationStore) -> Option<u64> {
        let record = store.record(self);
        record
            .cost
            .filter(|cost| record.mode == CostMode::DuringCharge && record.paid < cost.amount)?;
        if record.waiting_for_funds
            || record.held
            || record.queue.is_some_and(|queue| queue.casting)
        {
            return None;
        }
        let clock = record.clock?;
        clock.deadline(record.next_charge_work())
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
            due_frame: if record.held || queue.casting {
                None
            } else {
                queue.retry_due.or_else(|| {
                    record
                        .clock
                        .and_then(|clock| clock.deadline(clock.duration_units()))
                })
            },
        }
    }
}
