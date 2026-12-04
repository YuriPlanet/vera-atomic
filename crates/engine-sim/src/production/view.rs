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
    pub cast: Option<(EntityId, CastId)>,
}

impl Sim {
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
            .min(self.production_global_slots());
        if let Some(cost) = candidate.cost
            && cost.amount > 0
        {
            let payer = candidate
                .payer
                .ok_or(UiObservationError::InvalidReference)?;
            available = available.min(self.operation_affordable_count(payer, cost));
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
            OperationId::EntityCast { .. } => return None,
        };
        let lane = self.lane(index)?;
        // IDs increase globally and orders are appended or removed without reordering.
        let position = lane
            .orders
            .binary_search_by_key(&order_id, |order| order.queue(&self.operation_store).id)
            .ok()?;
        let handle = *lane.orders.get(position)?;
        let order = handle.queue(&self.operation_store);
        let executor = handle.executor(&self.operation_store);
        let record = self.operation_store.record(handle);
        let cast = if order.casting {
            self.queued_cast_id(handle)
                .and_then(|cast| self.registry.id(executor).map(|entity| (entity, cast)))
        } else {
            None
        };
        Some(ProductionOperationView {
            ability: record.ability,
            held: record.held,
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
                if def.scope.unwrap_or(Scope::Entity) != Scope::Entity {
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
                    && !self.rules.templates()[template.0 as usize]
                        .weapon_slots
                        .iter()
                        .any(|slot| {
                            self.rules
                                .weapon_slots
                                .get(slot.0 as usize)
                                .and_then(|slot| slot.ability)
                                .and_then(|ability| self.rules.abilities.get(ability.0 as usize))
                                .is_some_and(|ability| ability.queue_manager == Some(manager))
                        })
                {
                    return Err(UiObservationError::InvalidReference);
                }
                let key = QueueKey::Entity(slot, manager);
                (key, self.production.registry.lookup(key))
            }
            UiQueueRef::House { .. } => {
                if def.scope.unwrap_or(Scope::Entity) != Scope::House {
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
            capacity: def.capacity.unwrap_or(1),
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
        let concurrency = match def.mode {
            Some(QueueMode::MultiThreadParallel) => usize::from(def.concurrency.unwrap_or(1)),
            _ => 1,
        };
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
                Some(_) if order.retry_due.is_some() => UiProductionPhase::WaitingExit,
                Some(clock) if clock.is_complete(self.frame) => UiProductionPhase::Ready,
                Some(clock) if !clock.running() => UiProductionPhase::Paused,
                Some(_) => UiProductionPhase::Charging,
            };
            result.orders.push(UiProductionOrder {
                held: record.held,
                waiting_for_funds: record.waiting_for_funds,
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
