// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(crate) struct ProductionAdmission {
    pub(crate) id: ProductionOrderId,
    pub(crate) operation: OperationHandle,
}

impl Sim {
    fn lane_length(&self, key: QueueKey) -> usize {
        self.production
            .registry
            .lookup(key)
            .and_then(|handle| self.production.lanes.get(handle.slot as usize))
            .and_then(Option::as_ref)
            .filter(|lane| lane.key == key)
            .map_or(0, |lane| lane.orders.len())
    }
    pub(crate) fn local_queue_free(
        &self,
        source: SlotHandle,
        id: engine_schema::QueueManagerId,
    ) -> usize {
        let used =
            self.lane_length(QueueKey::Entity(source, id)) + self.retained_places(source, id);
        usize::from(self.rules.queue_managers[id.0 as usize].capacity).saturating_sub(used)
    }
    pub(crate) fn production_slots(
        &self,
        factory: SlotHandle,
        ability: AbilityId,
    ) -> Option<(QueueKey, usize, usize)> {
        let def = self.rules.abilities.get(ability.0 as usize)?;
        let manager_id = def.queue_manager?;
        let manager = self.rules.queue_managers.get(manager_id.0 as usize)?;
        let key = match manager.scope {
            Scope::Entity => QueueKey::Entity(factory, manager_id),
            Scope::House => QueueKey::House(self.owner_slot(factory)?, manager_id),
            _ => return None,
        };
        let used = self.lane_length(key);
        let mut capacity = usize::from(manager.capacity);
        if manager.scope == Scope::Entity {
            capacity = capacity.saturating_sub(self.retained_places(factory, manager_id));
        }
        // Reserved exits have a unique trigger per vacancy. Count only actual
        // workstations here. A research order can share the lane without a pad.
        if def.uses_exits() && manager.service.is_some_and(|s| s.vacancy_delay.is_none()) {
            let free = match key {
                QueueKey::Entity(_, _) => self.service_vacancies(factory, manager_id).count(),
                QueueKey::House(house, _) => self
                    .production
                    .house_factories
                    .candidates(house, ability)
                    .flat_map(|host| self.service_vacancies(host, manager_id))
                    .take(capacity)
                    .count(),
            };
            capacity = capacity.min(free);
        }
        Some((key, used, capacity))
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
    ) -> Option<ProductionCandidate> {
        self.queue_candidate(factory, ability, TriggerContext::Manual)
    }

    pub(crate) fn queue_candidate(
        &self,
        factory: SlotHandle,
        ability: AbilityId,
        trigger: TriggerContext,
    ) -> Option<ProductionCandidate> {
        if !self.is_alive_slot(factory) {
            return None;
        }
        let initiator_house = self.owner_slot(factory)?;
        let def = self.rules.abilities.get(ability.0 as usize)?;
        let vacancy = def.activation.triggers == Some(TriggerMode::VACANCY);
        if vacancy != matches!(trigger, TriggerContext::Vacancy { .. }) {
            return None;
        }
        if let TriggerContext::Vacancy { host, index, due } = trigger
            && (host != factory || !self.pending_vacancy(factory, def.queue_manager?, index, due))
        {
            return None;
        }
        if self.targeted_ability_disabled(factory, ability)
            || !self.queue_target_input_supported(ability, trigger)
        {
            return None;
        }
        if !self.factory_executor_eligible(factory, ability)
            || self.product_order_capacity(initiator_house, ability) == 0
        {
            return None;
        }
        let manager = def.queue_manager?;
        let key = if vacancy
            && !self.rules.queue_managers[manager.0 as usize]
                .service?
                .queue_vacancies
        {
            QueueKey::Entity(factory, manager)
        } else {
            if self.production_global_slots() == 0 {
                return None;
            }
            let (key, used, capacity) = self.production_slots(factory, ability)?;
            if used >= capacity {
                return None;
            }
            key
        };
        let charge = u64::try_from(def.charge_time.unwrap_or(0)).ok()?;
        self.frame.checked_add(charge)?;
        let admission_cost =
            crate::operation_store::OperationRecord::upfront_cost(def.payment.first());
        let payer =
            self.resolve_operation_payer(factory, initiator_house, def.costs().first().copied())?;
        Some(ProductionCandidate {
            initiator_house,
            payer,
            cost: admission_cost,
            key,
            trigger,
        })
    }

    /// A targeted queue operation needs an input path unless its trigger already binds a target.
    pub(crate) fn queue_target_input_supported(
        &self,
        ability: AbilityId,
        trigger: TriggerContext,
    ) -> bool {
        let Some(def) = self.rules.abilities.get(ability.0 as usize) else {
            return false;
        };
        if def.search_area.is_none() || trigger.weapon().is_some() {
            return true;
        }
        self.weapons.first_input_step(ability).is_some()
            && (!trigger.is_automatic()
                || self
                    .queue_automatic_inputs
                    .get(ability.0 as usize)
                    .copied()
                    .unwrap_or(false))
    }

    pub(super) fn factory_executor_eligible(
        &self,
        factory: SlotHandle,
        ability: AbilityId,
    ) -> bool {
        let Some(pose) = self.spatial_pose_slot(factory) else {
            return false;
        };
        let Some(def) = self.rules.abilities.get(ability.0 as usize) else {
            return false;
        };
        // Check both the issuer and the actual executor of a shared order.
        if def.queue_manager.is_some()
            && self.topology_blueprint_pending(factory)
            && self.template_slot(factory).is_some_and(|id| {
                self.rules.templates()[id.0 as usize].production_requires_placement
            })
        {
            return false;
        }
        // The final placement transaction checks the chosen cell, independently
        // of how this executor acquired its target.
        pose.surface_id == 0
            || def
                .produce_entity
                .is_none_or(|child| self.ballistic_product(child))
    }

    pub(super) fn ballistic_product(&self, child: TemplateId) -> bool {
        self.rules.templates()[child.0 as usize]
            .locomotor
            .is_some_and(|l| {
                self.rules.locomotors[l.0 as usize].mode
                    == Some(engine_schema::LocomotorMode::Ballistic)
            })
    }

    /// Commit an already arbitrated order. The caller owns the counter write.
    pub(crate) fn enqueue_prepaid(
        &mut self,
        factory: SlotHandle,
        ability: AbilityId,
        candidate: ProductionCandidate,
    ) -> Option<(ProductionOrderId, OperationHandle)> {
        let handle = self.production.registry.ensure(candidate.key)?;
        let id = ProductionOrderId(self.production.next_id);
        if let Some(next) = self.production.next_id.checked_add(1) {
            self.production.next_id = next;
        } else {
            self.production.exhausted = true;
        }
        let key = candidate.key;
        let operation =
            self.create_operation(ability, candidate.initiator_house, candidate.payer, None);
        self.operation_store.record_mut(operation).trigger = candidate.trigger;
        self.operation_store.record_mut(operation).queue = Some(QueueOperation {
            id,
            factory: candidate.trigger.weapon().is_none().then_some(factory),
            phase: QueuePhase::Charging,
            lane: handle,
        });
        self.append_order(handle, key, factory, operation);
        self.production.count += 1;
        Some((id, operation))
    }

    pub(super) fn append_order(
        &mut self,
        handle: LaneHandle,
        key: QueueKey,
        factory: SlotHandle,
        operation: OperationHandle,
    ) {
        let index = handle.slot as usize;
        if self.production.lanes.len() <= index {
            self.production.lanes.resize_with(index + 1, || None);
        }
        let mut lane = self.production.lanes[index].take().unwrap_or_else(|| Lane {
            key,
            handle,
            factory,
            ready: None,
            charge: None,
            orders: VecDeque::new(),
        });
        self.unschedule_production_lane(&lane);
        lane.orders.push_back(operation);
        self.reschedule_next(lane);
    }

    /// Atomically admit and charge a request after its caller checks start conditions.
    pub(crate) fn admit_production(
        &mut self,
        factory: SlotHandle,
        ability: AbilityId,
        trigger: TriggerContext,
    ) -> Option<ProductionAdmission> {
        let candidate = self.queue_candidate(factory, ability, trigger)?;
        self.admit_candidate(factory, ability, candidate)
    }

    pub(crate) fn admit_candidate(
        &mut self,
        factory: SlotHandle,
        ability: AbilityId,
        candidate: ProductionCandidate,
    ) -> Option<ProductionAdmission> {
        if let Some(cost) = candidate.cost
            && !self.can_fund_ability(ability, candidate.payer, cost)
        {
            return None;
        }
        let (id, operation) = self.enqueue_prepaid(factory, ability, candidate)?;
        if let Some(cost) = candidate.cost {
            self.debit_installments(*self.operation_store.record(operation), 0, cost.amount);
        }
        Some(ProductionAdmission { id, operation })
    }

    /// The weapon adapter has already checked target conditions and work budget.
    pub(crate) fn enqueue_weapon_operation(
        &mut self,
        ability: AbilityId,
        trigger: crate::operation_store::WeaponTrigger,
    ) -> Option<OperationHandle> {
        let operation = self
            .admit_production(trigger.shooter, ability, TriggerContext::Weapon(trigger))?
            .operation;
        Some(operation)
    }
}
