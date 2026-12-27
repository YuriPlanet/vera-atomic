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
        for handle in self.production.registry.entity_lanes(factory) {
            let index = handle.slot as usize;
            let Some(lane) = self.production.lanes.get_mut(index).and_then(Option::take) else {
                continue;
            };
            self.unschedule_production_lane(&lane);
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
    pub(super) fn take_order(
        &mut self,
        handle: LaneHandle,
        id: ProductionOrderId,
    ) -> Option<(OperationHandle, Lane)> {
        let (pos, _) = self.lane_order(self.lane(handle)?, id)?;
        let index = handle.slot as usize;
        let mut lane = self.production.lanes[index].take()?;
        self.unschedule_production_lane(&lane);
        let order = lane.orders.remove(pos).expect("validated production order");
        Some((order, lane))
    }

    pub(super) fn remove_production_order(
        &mut self,
        handle: LaneHandle,
        id: ProductionOrderId,
        refund: bool,
        cancel_session: bool,
    ) -> bool {
        let Some((order, lane)) = self.take_order(handle, id) else {
            return false;
        };
        let queue = order.queue(&self.operation_store);
        if cancel_session && let Some(watches) = &mut self.watches {
            watches.receipts.cancelled(order);
        }
        if queue.casting() && cancel_session {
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
            if queue.casting() && self.queued_cast_executing(order) {
                committing.push_back(order);
            } else {
                removed.push_back(order);
            }
        }
        for order in &removed {
            let queue = order.queue(&self.operation_store);
            if queue.casting() {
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

    /// Check uncommitted orders in lane and FIFO order, including paid exits.
    /// Decide before refunding so one credit cannot change a sibling's result.
    pub(crate) fn abandon_disallowed_production(&mut self) {
        let mut removals = VecDeque::new();
        for index in self.production.active_lanes.iter_from(0) {
            let Some(lane) = self.production.lanes[index].as_ref() else {
                continue;
            };
            for &order in &lane.orders {
                let record = self.operation_store.record(order);
                let Some(condition) = self.rules.abilities[record.ability.0 as usize].abandon_when
                else {
                    continue;
                };
                if (record.charge_complete && !order.queue(&self.operation_store).releasing())
                    || record.refund_committed
                    || self.queued_cast_executing(order)
                {
                    continue;
                }
                let house = record.initiator_house;
                let event = Event {
                    bucket: None,
                    subject: SlotTarget::House(house),
                    source: None,
                    caster_house: Some(house),
                    target: None,
                    target_cell: None,
                    target_surface: None,
                    depth: 0,
                    sequence_parent: None,
                };
                // A shared, reset-every-frame counter can starve later lanes forever.
                let mut budget = crate::MAX_UI_BUTTON_CONDITION_WORK;
                match self.target_condition(event, condition, &mut budget) {
                    Ok(true) => removals.push_back((lane.handle, order)),
                    Ok(false) => {}
                    Err(()) => self.production.diagnostics.push(ProductionDiagnostic {
                        kind: ProductionDiagnosticKind::AdmissionWorkLimit,
                    }),
                }
            }
        }
        while let Some(&(handle, _)) = removals.front() {
            let index = handle.slot as usize;
            let mut lane = self.production.lanes[index]
                .take()
                .expect("active production lane");
            self.unschedule_production_lane(&lane);
            // Both sequences are in FIFO order, even after a factory handoff.
            let mut removed = VecDeque::new();
            lane.orders.retain(|&order| {
                if removals.front() == Some(&(handle, order)) {
                    removals.pop_front();
                    removed.push_back(order);
                    false
                } else {
                    true
                }
            });
            for &order in &removed {
                if let Some(watches) = &mut self.watches {
                    watches.receipts.cancelled(order);
                }
                if order.queue(&self.operation_store).casting() {
                    self.cancel_queued_cast(order);
                }
                self.release_production_capacity(
                    self.operation_store.record(order).initiator_house,
                    1,
                );
            }
            self.refund_orders(removed.iter().copied(), &[]);
            for order in removed {
                self.release_queue_owner(order);
            }
            self.reschedule_next(lane);
        }
    }
}
