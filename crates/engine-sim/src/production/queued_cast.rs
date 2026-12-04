// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(crate) fn note_queued_product_completed(&mut self) {
        self.production.work.produced += 1;
    }

    /// Route cast-identified hold commands to the authoritative queue order.
    pub(crate) fn hold_queued_cast_order(
        &mut self,
        house: HouseId,
        lane: usize,
        id: ProductionOrderId,
        held: bool,
    ) {
        let Some(key) = self
            .production
            .lanes
            .get(lane)
            .and_then(Option::as_ref)
            .map(|lane| lane.key)
        else {
            return;
        };
        let operation = match key {
            QueueKey::Entity(owner, _) => {
                let Some(entity) = self.registry.id(owner) else {
                    return;
                };
                OperationId::EntityProduction { entity, order: id }
            }
            QueueKey::House(_, manager) => OperationId::HouseProduction { manager, order: id },
        };
        self.set_production_hold(house, operation, held);
    }

    /// Refund for an invalidated queued session, excluding entity lanes that
    /// the normal factory-destruction arbitration already refunds wholesale.
    pub(crate) fn production_refund_for_queued(
        &self,
        lane: usize,
        id: ProductionOrderId,
        caster: SlotHandle,
        invalidated: &[SlotHandle],
    ) -> Option<(HouseId, CounterId, i64)> {
        let lane = self.production.lanes.get(lane)?.as_ref()?;
        if matches!(lane.key, QueueKey::Entity(owner, _) if invalidated.contains(&owner)) {
            return None;
        }
        let order = lane.orders.iter().find(|order| {
            order.id == id
                && order.casting
                && order.factory == caster
                && self.operation_store.record(order.operation).paid > 0
        })?;
        let record = self.operation_store.record(order.operation);
        (!record.refund_committed).then_some((record.payer, record.cost?.counter, record.paid))
    }

    /// Mark a refund already committed by the enclosing event bucket.
    pub(crate) fn mark_queued_refund_committed(
        &mut self,
        lane: usize,
        id: ProductionOrderId,
        caster: SlotHandle,
    ) {
        let operation = self
            .production
            .lanes
            .get(lane)
            .and_then(Option::as_ref)
            .and_then(|lane| {
                lane.orders
                    .iter()
                    .find(|order| order.id == id && order.casting && order.factory == caster)
            })
            .map(|order| order.operation);
        if let Some(operation) = operation {
            self.operation_store.record_mut(operation).refund_committed = true;
        }
    }

    /// Resolve the original queue slot only after its associated cast has ended.
    pub(crate) fn finish_queued_cast(
        &mut self,
        lane: usize,
        id: ProductionOrderId,
        caster: SlotHandle,
        success: bool,
        refund: bool,
    ) -> bool {
        let matches = self
            .production
            .lanes
            .get(lane)
            .and_then(Option::as_ref)
            .is_some_and(|lane| {
                lane.orders
                    .iter()
                    .any(|order| order.id == id && order.casting && order.factory == caster)
            });
        matches && self.remove_production_order(lane, id, !success && refund, false)
    }
}
