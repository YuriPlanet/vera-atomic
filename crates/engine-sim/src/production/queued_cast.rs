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
                lane.orders.iter().any(|order| {
                    let queue = order.queue(&self.operation_store);
                    queue.id == id && queue.casting && queue.factory == caster
                })
            });
        matches && self.remove_production_order(lane, id, !success && refund, false)
    }
}
