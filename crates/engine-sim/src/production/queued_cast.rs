// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(super) fn release_queue_owner(&mut self, operation: OperationHandle) {
        let record = *self.operation_store.record(operation);
        if record.queue.is_some_and(|queue| !queue.casting)
            && let Some(weapon) = record.trigger.weapon()
        {
            self.unregister_weapon_operation(weapon.shooter, weapon.weapon_index, operation);
        }
        self.release_operation(operation);
    }

    pub(crate) fn cancel_weapon_queue_operation(
        &mut self,
        operation: OperationHandle,
        refund: bool,
    ) -> bool {
        let Some(record) = self.operation_store.get(operation) else {
            return false;
        };
        if record.trigger.weapon().is_none() {
            return false;
        }
        let Some(queue) = record.queue else {
            return false;
        };
        self.remove_production_order(queue.lane, queue.id, refund, true)
    }

    pub(crate) fn note_queued_product_completed(&mut self) {
        self.production.work.produced += 1;
    }

    /// Route cast-identified hold commands to the authoritative queue order.
    pub(crate) fn hold_queued_cast_order(
        &mut self,
        house: HouseId,
        lane: LaneHandle,
        id: ProductionOrderId,
        held: bool,
    ) {
        let Some(key) = self
            .production
            .lanes
            .get(lane.slot as usize)
            .and_then(Option::as_ref)
            .filter(|entry| entry.handle == lane)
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
        lane: LaneHandle,
        id: ProductionOrderId,
        caster: SlotHandle,
        success: bool,
        refund: bool,
    ) -> bool {
        let matches = self
            .production
            .lanes
            .get(lane.slot as usize)
            .and_then(Option::as_ref)
            .filter(|entry| entry.handle == lane)
            .is_some_and(|lane| {
                lane.orders.iter().any(|order| {
                    let queue = order.queue(&self.operation_store);
                    queue.id == id
                        && queue.casting
                        && order.executor(&self.operation_store) == caster
                })
            });
        matches && self.remove_production_order(lane, id, !success && refund, false)
    }
}
