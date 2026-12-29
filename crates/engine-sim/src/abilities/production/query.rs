// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    // Handoff appends older IDs after the recipient's orders. Preserve FIFO.
    pub(super) fn lane_order(
        &self,
        lane: &Lane,
        id: ProductionOrderId,
    ) -> Option<(usize, OperationHandle)> {
        lane.orders
            .iter()
            .copied()
            .enumerate()
            .find(|(_, order)| order.queue(&self.operation_store).id == id)
    }

    pub(super) fn lane(&self, handle: LaneHandle) -> Option<&Lane> {
        let key = self.production.registry.key(handle)?;
        self.production
            .lanes
            .get(handle.slot as usize)?
            .as_ref()
            .filter(|lane| lane.handle == handle && lane.key == key)
    }

    /// All queues mounted by this entity, including its shared House queues.
    pub(super) fn actor_lanes(&self, actor: SlotHandle) -> Vec<LaneHandle> {
        let mut lanes = self.production.registry.entity_lanes(actor);
        let Some(house) = self.owner_slot(actor) else {
            return lanes;
        };
        let Some(template) = self.template_slot(actor) else {
            return lanes;
        };
        let def = &self.rules.templates()[template.0 as usize];
        for ability in def.abilities.iter().copied() {
            if let Some(manager) = self
                .rules
                .abilities
                .get(ability.0 as usize)
                .and_then(|def| def.queue_manager)
                && let Some(handle) = self
                    .production
                    .registry
                    .lookup(QueueKey::House(house, manager))
            {
                lanes.push(handle);
            }
        }
        lanes.sort_unstable();
        lanes.dedup();
        lanes
    }

    pub(super) fn actor_order_lane(
        &self,
        actor: SlotHandle,
        id: ProductionOrderId,
    ) -> Option<LaneHandle> {
        self.actor_lanes(actor).into_iter().find(|&handle| {
            self.lane(handle)
                .and_then(|lane| self.lane_order(lane, id))
                .is_some()
        })
    }

    /// Aggregate the actor's distinct manager queues in global order-id order.
    pub fn production_queue(&self, factory: EntityId) -> Vec<ProductionOrderSnapshot> {
        let Some(factory) = self.registry.get(factory) else {
            return Vec::new();
        };
        let mut orders: Vec<_> = self
            .actor_lanes(factory)
            .into_iter()
            .filter_map(|handle| self.lane(handle))
            .flat_map(|lane| lane.orders.iter().map(|order| order.snapshot(self)))
            .collect();
        orders.sort_unstable_by_key(|order| order.id);
        orders
    }

    /// Only the factory actually serving a lane may present its active work.
    pub fn production_active(&self, factory: EntityId) -> bool {
        let Some(actor) = self.registry.get(factory) else {
            return false;
        };
        self.actor_lanes(actor)
            .into_iter()
            .filter_map(|key| self.lane(key))
            .any(|lane| {
                lane.factory == actor
                    && lane
                        .orders
                        .front()
                        .is_some_and(|&order| !self.operation_store.record(order).held)
            })
    }
    /// First product physically being released by this executor. An occupied
    /// exit stays open while its original cast waits for a legal birth.
    pub fn releasing_product(&self, factory: EntityId) -> Option<TemplateId> {
        let actor = self.registry.get(factory)?;
        if let Some(ability) = self.production.tracks.open(actor, self.frame) {
            return self.rules.abilities[ability.0 as usize].produce_entity;
        }
        self.operation_store
            .casts
            .iter_caster(actor)
            .filter_map(|order| {
                let record = self.operation_store.record(order);
                let queue = record.queue?;
                if record.held || !queue.releasing() || queue.factory != Some(actor) {
                    return None;
                }
                let ability = &self.rules.abilities[record.ability.0 as usize];
                (ability.uses_exits() && ability.exit_track().is_none())
                    .then_some((queue.id, ability.produce_entity?))
            })
            .min_by_key(|&(id, _)| id)
            .map(|(_, product)| product)
    }

    pub fn production_queue_is_empty(&self, factory: EntityId) -> bool {
        let Some(factory) = self.registry.get(factory) else {
            return true;
        };
        self.actor_lanes(factory)
            .into_iter()
            .all(|handle| self.lane(handle).is_none_or(|lane| lane.orders.is_empty()))
    }

    pub fn house_production_queue(
        &self,
        house: HouseId,
        manager: QueueManagerId,
    ) -> Vec<ProductionOrderSnapshot> {
        let Some(handle) = self
            .production
            .registry
            .lookup(QueueKey::House(house, manager))
        else {
            return Vec::new();
        };
        self.lane(handle).map_or_else(Vec::new, |lane| {
            lane.orders
                .iter()
                .map(|order| order.snapshot(self))
                .collect()
        })
    }

    pub fn house_production_order(
        &self,
        house: HouseId,
        manager: QueueManagerId,
        id: ProductionOrderId,
    ) -> Option<ProductionOrderSnapshot> {
        let handle = self
            .production
            .registry
            .lookup(QueueKey::House(house, manager))?;
        self.lane_order(self.lane(handle)?, id)
            .map(|(_, order)| order.snapshot(self))
    }

    pub(crate) fn production_idle(&self, factory: SlotHandle, ability: AbilityId) -> bool {
        self.production_slots(factory, ability)
            .and_then(|(key, _, _)| self.production.registry.lookup(key))
            .and_then(|handle| self.lane(handle))
            .is_none_or(|lane| lane.orders.is_empty())
    }
}
