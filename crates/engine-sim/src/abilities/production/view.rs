// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::ui_view::{
    UiObservationError, UiProductionOrder, UiProductionPhase, UiProductionQueue, UiProgress,
    UiQueueRef,
};

/// The live order and, once it has entered casting, its exact cast session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProductionOperationView {
    pub ability: AbilityId,
    pub held: bool,
    /// A suspended first order still owns the lane. A queued tail does not.
    pub at_head: bool,
    pub cast: Option<(EntityId, CastId)>,
}

impl Sim {
    /// Current price of a new order for the observer. This reads only the
    /// observer's public billing inputs, never another house or a queued bill.
    pub fn observe_ability_costs(
        &self,
        observer: HouseId,
        ability: AbilityId,
        budget: &mut usize,
    ) -> Result<impl Iterator<Item = AbilityCost> + '_, UiObservationError> {
        self.ui_house(observer)?;
        let def = self
            .rules
            .abilities
            .get(ability.0 as usize)
            .ok_or(UiObservationError::InvalidReference)?;
        let work = def.costs().len()
            + def
                .cost_scale()
                .map_or(0, |id| self.rules.value_exprs[id.0 as usize].ops.len());
        *budget = budget
            .checked_sub(work)
            .ok_or(UiObservationError::BudgetExceeded)?;
        let quote = crate::operation_store::PaymentBasis::from_rule(def)
            .and_then(|basis| self.opening_quote(observer, def, basis));
        Ok(def.costs().iter().copied().map(move |mut line| {
            if let Some(basis) = quote {
                line.amount = basis.quote(line.amount);
            }
            line
        }))
    }

    /// Current batch capacity, including the queue, global limit, and upfront affordability.
    /// Start conditions remain subject to the separate bounded admission observation.
    pub fn observe_production_batch_capacity(
        &self,
        observer: HouseId,
        entity: EntityId,
        ability: AbilityId,
    ) -> Result<usize, UiObservationError> {
        let factory = self.ui_owned(observer, entity)?;
        let template = self
            .template_slot(factory)
            .ok_or(UiObservationError::InvalidEntity)?;
        if !self.rules.templates()[template.0 as usize]
            .abilities
            .contains(&ability)
        {
            return Err(UiObservationError::InvalidReference);
        }
        let Some(candidate) = self.production_candidate(factory, ability) else {
            return Ok(0);
        };
        let (_, used, capacity) = self
            .production_slots(factory, ability)
            .ok_or(UiObservationError::InvalidReference)?;
        let mut available = capacity
            .saturating_sub(used)
            .min(self.production_global_slots())
            .min(self.product_order_capacity(observer, ability));
        if let Some(cost) = candidate.cost
            && cost.amount > 0
        {
            let payer = candidate
                .payer
                .ok_or(UiObservationError::InvalidReference)?;
            for (p, price) in self.bill(ability, observer, payer) {
                available = available.min(self.operation_affordable_count(p, price));
            }
        }
        Ok(available)
    }

    /// Observe an exact live order belonging to the trusted observer's House.
    pub fn observe_production_operation(
        &self,
        observer: HouseId,
        operation: OperationId,
    ) -> Option<ProductionOperationView> {
        self.ui_house(observer).ok()?;
        let (index, order_id) = match operation {
            OperationId::EntityProduction { entity, order } => {
                let slot = self.ui_owned(observer, entity).ok()?;
                let handle = self.actor_order_lane(slot, order)?;
                let lane = self.lane(handle)?;
                if !matches!(lane.key, QueueKey::Entity(owner, _) if owner == slot) {
                    return None;
                }
                (handle, order)
            }
            OperationId::HouseProduction { manager, order } => {
                let handle = self
                    .production
                    .registry
                    .lookup(QueueKey::House(observer, manager))?;
                let lane = self.lane(handle)?;
                if lane.key != QueueKey::House(observer, manager) {
                    return None;
                }
                (handle, order)
            }
            OperationId::Cast { .. } => return None,
        };
        let lane = self.lane(index)?;
        let (position, handle) = self.lane_order(lane, order_id)?;
        let order = handle.queue(&self.operation_store);
        let executor = handle.executor(&self.operation_store);
        let record = self.operation_store.record(handle);
        let cast = if order.casting() {
            self.queued_cast_id(handle)
                .and_then(|cast| self.registry.id(executor).map(|entity| (entity, cast)))
        } else {
            None
        };
        Some(ProductionOperationView {
            ability: record.ability,
            held: record.held,
            at_head: position == 0,
            cast,
        })
    }

    /// Observe one queue belonging to the trusted observer's House.
    pub fn observe_production(
        &self,
        observer: HouseId,
        key: UiQueueRef,
    ) -> Result<UiProductionQueue, UiObservationError> {
        self.observe_production_inner(observer, key, false, None)
    }
    pub fn observe_production_bounded(
        &self,
        observer: HouseId,
        key: UiQueueRef,
        remaining: &mut usize,
    ) -> Result<UiProductionQueue, UiObservationError> {
        self.observe_production_inner(observer, key, false, Some(remaining))
    }
    pub(crate) fn observe_production_inner(
        &self,
        observer: HouseId,
        key: UiQueueRef,
        mounted: bool,
        remaining: Option<&mut usize>,
    ) -> Result<UiProductionQueue, UiObservationError> {
        self.ui_house(observer)?;
        let manager = match key {
            UiQueueRef::Entity { manager, .. } | UiQueueRef::House { manager } => manager,
        };
        let def = self
            .rules
            .queue_managers
            .get(manager.0 as usize)
            .ok_or(UiObservationError::InvalidReference)?;
        let (expected, index) = match key {
            UiQueueRef::Entity { entity, .. } => {
                if def.scope != Scope::Entity {
                    return Err(UiObservationError::Unsupported);
                }
                let slot = self.ui_owned(observer, entity)?;
                let template = self
                    .template_slot(slot)
                    .ok_or(UiObservationError::InvalidEntity)?;
                if !mounted
                    && !self.rules.templates()[template.0 as usize]
                        .abilities
                        .iter()
                        .any(|id| {
                            self.rules
                                .abilities
                                .get(id.0 as usize)
                                .is_some_and(|ability| ability.queue_manager == Some(manager))
                        })
                {
                    return Err(UiObservationError::InvalidReference);
                }
                let key = QueueKey::Entity(slot, manager);
                (key, self.production.registry.lookup(key))
            }
            UiQueueRef::House { .. } => {
                if def.scope != Scope::House {
                    return Err(UiObservationError::Unsupported);
                }
                (
                    QueueKey::House(observer, manager),
                    self.production
                        .registry
                        .lookup(QueueKey::House(observer, manager)),
                )
            }
        };
        let mut result = UiProductionQueue {
            key,
            capacity: def.capacity,
            orders: Vec::new(),
        };
        let Some(lane) = index
            .and_then(|handle| self.lane(handle))
            .filter(|lane| lane.key == expected)
        else {
            return Ok(result);
        };
        if let Some(remaining) = remaining {
            *remaining = remaining
                .checked_sub(lane.orders.len())
                .ok_or(UiObservationError::BudgetExceeded)?;
        }
        let concurrency = usize::from(def.concurrency);
        for (index, &handle) in lane.orders.iter().enumerate() {
            let record = self.operation_store.record(handle);
            let order = handle.queue(&self.operation_store);
            let executor = handle.executor(&self.operation_store);
            let assigned = match key {
                UiQueueRef::Entity { .. } => {
                    Some(index < concurrency && self.is_spatial(lane.factory))
                }
                UiQueueRef::House { .. } => {
                    if record.clock.is_some_and(|clock| clock.running()) {
                        Some(true)
                    } else if !self.is_alive_slot(executor)
                        || self.owner_slot(executor) != Some(observer)
                        || (record.trigger.weapon().is_some() && !self.is_spatial(executor))
                        || (record.trigger.weapon().is_none()
                            && !self.factory_executor_eligible(executor, record.ability))
                    {
                        Some(false)
                    } else {
                        None
                    }
                }
            };
            let progress = record
                .clock
                .map(|clock| UiProgress::from_clock(clock, self.frame));
            let phase = match record.clock {
                _ if record.held => UiProductionPhase::Paused,
                None => UiProductionPhase::Queued,
                Some(_) if assigned == Some(false) => UiProductionPhase::Paused,
                Some(_) if order.phase == QueuePhase::WaitingExit => UiProductionPhase::WaitingExit,
                Some(clock) if clock.is_complete(self.frame) => UiProductionPhase::Ready,
                Some(clock) if !clock.running() => UiProductionPhase::Paused,
                Some(_) => UiProductionPhase::Charging,
            };
            result.orders.push(UiProductionOrder {
                held: record.held,
                waiting_for_funds: record.waiting_on.is_some(),
                id: order.id,
                ability: record.ability,
                progress,
                phase,
                assigned,
            });
        }
        Ok(result)
    }
}
