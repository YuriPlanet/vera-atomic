// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(crate) fn production_slots(
        &self,
        factory: SlotHandle,
        ability: AbilityId,
    ) -> Option<(QueueKey, usize, usize)> {
        let def = self.rules.abilities.get(ability.0 as usize)?;
        let manager_id = def.queue_manager?;
        let manager = self.rules.queue_managers.get(manager_id.0 as usize)?;
        let key = match manager.scope.unwrap_or(Scope::Entity) {
            Scope::Entity => QueueKey::Entity(factory, manager_id),
            Scope::House => QueueKey::House(self.owner_slot(factory)?, manager_id),
            _ => return None,
        };
        let index = match key {
            QueueKey::Entity(factory, _) => Some(factory.slot as usize),
            QueueKey::House(house, manager) => self.production.house_factories.lane(house, manager),
        };
        let used = index
            .and_then(|index| self.production.lanes.get(index))
            .and_then(Option::as_ref)
            .filter(|lane| lane.key == key)
            .map_or(0, |lane| lane.orders.len());
        Some((key, used, usize::from(manager.capacity.unwrap_or(1))))
    }

    pub(crate) fn production_global_slots(&self) -> usize {
        if self.production.exhausted {
            return 0;
        }
        let ids = usize::try_from(u64::MAX - self.production.next_id)
            .unwrap_or(usize::MAX)
            .saturating_add(1);
        MAX_ENTITIES.saturating_sub(self.production.count).min(ids)
    }

    /// Check live admission for an ability mounted and validated at initialization.
    pub(crate) fn production_candidate(
        &self,
        factory: SlotHandle,
        ability: AbilityId,
    ) -> Option<(HouseId, Option<AbilityCost>)> {
        if self.map.is_none()
            || !self.is_alive_slot(factory)
            || self.production.exhausted
            || self.production.count >= MAX_ENTITIES
        {
            return None;
        }
        let payer = self.owner_slot(factory)?;
        if self.spatial_pose_slot(factory)?.layer != Layer::Ground {
            return None;
        }
        let template = self.template_slot(factory)?;
        let locomotor = self.rules.templates()[template.0 as usize].locomotor;
        if locomotor.is_some_and(|id| {
            self.rules
                .locomotors
                .get(id.0 as usize)
                .is_none_or(|l| !crate::movement::is_ground_mode(l.mode))
        }) {
            return None;
        }
        let def = self.rules.abilities.get(ability.0 as usize)?;
        let (key, used, capacity) = self.production_slots(factory, ability)?;
        let charge = u64::try_from(def.charge_time.unwrap_or(0)).ok()?;
        self.frame.checked_add(charge)?;
        if matches!(key, QueueKey::Entity(..))
            && let Some(lane) = self
                .production
                .lanes
                .get(factory.slot as usize)
                .and_then(Option::as_ref)
            && lane.key != key
        {
            return None;
        }
        let admission_cost = if matches!(
            def.cost_mode,
            Some(CostMode::DuringCharge | CostMode::PayOnCast)
        ) {
            None
        } else {
            def.cost
        };
        (used < capacity).then_some((payer, admission_cost))
    }

    /// Commit an already arbitrated order. The caller owns the counter write.
    pub(crate) fn enqueue_prepaid(
        &mut self,
        factory: SlotHandle,
        ability: AbilityId,
    ) -> Option<ProductionOrderId> {
        let (payer, admission_cost) = self.production_candidate(factory, ability)?;
        let def = &self.rules.abilities[ability.0 as usize];
        let id = ProductionOrderId(self.production.next_id);
        if let Some(next) = self.production.next_id.checked_add(1) {
            self.production.next_id = next;
        } else {
            self.production.exhausted = true;
        }
        let (key, _, _) = self.production_slots(factory, ability)?;
        let index = match key {
            QueueKey::Entity(factory, _) => factory.slot as usize,
            QueueKey::House(house, manager) => self
                .production
                .house_factories
                .ensure_lane(house, manager)?,
        };
        let operation = self
            .operation_store
            .insert(crate::operation_store::OperationRecord {
                ability,
                payer,
                cost: def.cost,
                mode: def.cost_mode.unwrap_or(CostMode::Prepay),
                paid: admission_cost.map_or(0, |cost| cost.amount),
                clock: None,
                held: false,
                waiting_for_funds: false,
                charge_complete: false,
                charge_due: None,
                refund_committed: false,
            });
        let order = Order {
            id,
            operation,
            factory,
            casting: false,
            retry_due: None,
        };
        if self.production.lanes.len() <= index {
            self.production.lanes.resize_with(index + 1, || None);
        }
        let mut lane = self.production.lanes[index].take().unwrap_or_else(|| Lane {
            key,
            index,
            factory,
            due: u64::MAX,
            charge_due: None,
            orders: VecDeque::new(),
        });
        self.production.unschedule(Ready {
            due: lane.due,
            factory: lane.factory,
            index: lane.index,
        });
        lane.orders.push_back(order);
        self.reschedule_next(lane);
        self.production.count += 1;
        Some(id)
    }

    /// Atomically admit and charge a request after its caller checks start conditions.
    pub(crate) fn admit_production(
        &mut self,
        factory: SlotHandle,
        ability: AbilityId,
    ) -> Option<(ProductionOrderId, Option<CounterId>)> {
        let (payer, cost) = self.production_candidate(factory, ability)?;
        if let Some(AbilityCost { counter, amount }) = cost
            && !self.operation_can_pay(payer, counter, amount)
        {
            return None;
        }
        let id = self.enqueue_prepaid(factory, ability)?;
        let changed = cost.and_then(|AbilityCost { counter, amount }| {
            self.operation_write_counter(payer, counter, -amount)
                .then_some(counter)
        });
        Some((id, changed))
    }
}
