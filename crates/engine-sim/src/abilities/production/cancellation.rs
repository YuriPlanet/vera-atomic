// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(crate) fn production_speed_changed(&mut self, factory: SlotHandle) {
        if let (Some(template), Some(house)) =
            (self.template_slot(factory), self.owner_slot(factory))
        {
            self.wake_house_factory_queues(template, house, Some(factory));
        }
        let speed = if self.is_spatial(factory) {
            self.combined_modifier(factory, engine_schema::ModifierKind::BuildSpeed)
        } else {
            0
        };
        for handle in self.production.registry.entity_lanes(factory) {
            let index = handle.slot as usize;
            let Some(lane) = self.production.lanes.get_mut(index).and_then(Option::take) else {
                continue;
            };
            self.unschedule_production_lane(&lane);
            for order in &lane.orders {
                let record = self.operation_store.record_mut(*order);
                if let Some(clock) = &mut record.clock {
                    clock.change_rate(
                        self.frame,
                        if record.waiting_for_funds || record.held {
                            0
                        } else {
                            speed
                        },
                    );
                }
            }
            self.reschedule_next(lane);
        }
    }
    pub(super) fn release_production_capacity(&mut self, payer: HouseId, freed: usize) {
        let was_full = self.production.count == MAX_ENTITIES;
        self.production.count -= freed;
        if was_full {
            self.auto_production.wake_all();
        } else {
            self.auto_production.wake(payer);
        }
    }
    pub(crate) fn cancel_production(&mut self, factory: SlotHandle, id: ProductionOrderId) -> bool {
        let Some(handle) = self.actor_order_lane(factory, id) else {
            return false;
        };
        self.cancel_production_at(handle, id)
    }
    pub(crate) fn cancel_house_production(
        &mut self,
        house: HouseId,
        manager: QueueManagerId,
        id: ProductionOrderId,
    ) -> bool {
        let Some(handle) = self
            .production
            .registry
            .lookup(QueueKey::House(house, manager))
        else {
            return false;
        };
        self.cancel_production_at(handle, id)
    }
    pub(super) fn cancel_production_at(
        &mut self,
        handle: LaneHandle,
        id: ProductionOrderId,
    ) -> bool {
        self.remove_production_order(handle, id, true, true)
    }
    pub(super) fn remove_production_order(
        &mut self,
        handle: LaneHandle,
        id: ProductionOrderId,
        refund: bool,
        cancel_session: bool,
    ) -> bool {
        if self.production.registry.key(handle).is_none() {
            return false;
        }
        let index = handle.slot as usize;
        let Some(mut lane) = self.production.lanes.get_mut(index).and_then(Option::take) else {
            return false;
        };
        let Some(pos) = lane
            .orders
            .iter()
            .position(|order| order.queue(&self.operation_store).id == id)
        else {
            self.production.lanes[index] = Some(lane);
            return false;
        };
        self.unschedule_production_lane(&lane);
        let order = lane.orders.remove(pos).expect("validated production order");
        let queue = order.queue(&self.operation_store);
        if queue.casting && cancel_session {
            self.cancel_queued_cast(order);
        }
        self.release_production_capacity(self.operation_store.record(order).initiator_house, 1);
        self.reschedule_next(lane);
        if refund {
            let record = *self.operation_store.record(order);
            self.credit_operation_refund(record, &[]);
        }
        self.release_queue_owner(order);
        true
    }
    pub(crate) fn remove_factory_production(&mut self, factory: SlotHandle, refund: bool) {
        for handle in self.production.registry.entity_lanes(factory) {
            self.remove_factory_lane(factory, handle, refund);
        }
    }
    pub(super) fn remove_factory_lane(
        &mut self,
        factory: SlotHandle,
        handle: LaneHandle,
        refund: bool,
    ) {
        let index = handle.slot as usize;
        let Some(mut lane) = self.production.lanes.get_mut(index).and_then(Option::take) else {
            return;
        };
        if lane.factory != factory {
            self.production.lanes[index] = Some(lane);
            return;
        }
        self.unschedule_production_lane(&lane);
        self.production.active_lanes.set(index, false);
        // A successful final cast may itself destroy its factory. Keep that
        // order and session alive until the current transaction returns.
        let mut committing = VecDeque::new();
        let mut removed = VecDeque::new();
        for order in lane.orders.drain(..) {
            let queue = order.queue(&self.operation_store);
            if queue.casting && self.queued_cast_executing(order) {
                committing.push_back(order);
            } else {
                removed.push_back(order);
            }
        }
        for order in &removed {
            let queue = order.queue(&self.operation_store);
            if queue.casting {
                self.cancel_queued_cast(*order);
            }
        }
        if let Some(order) = removed.front() {
            self.release_production_capacity(
                self.operation_store.record(*order).initiator_house,
                removed.len(),
            );
        }
        if refund {
            self.refund_orders(removed.iter().copied(), &[factory]);
        }
        for order in removed {
            self.release_queue_owner(order);
        }
        if !committing.is_empty() {
            lane.orders = committing;
            lane.ready = None;
            lane.charge = None;
            self.production.active_lanes.set(index, true);
            self.production.lanes[index] = Some(lane);
        } else {
            self.production.registry.release(handle);
        }
    }
}
