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
        let Some((payer, upfront)) = self.production_candidate(factory, ability) else {
            return Ok(0);
        };
        let (_, used, capacity) = self
            .production_slots(factory, ability)
            .ok_or(UiObservationError::InvalidReference)?;
        let mut available = capacity
            .saturating_sub(used)
            .min(self.production_global_slots());
        if let Some(cost) = upfront
            && cost.amount > 0
        {
            let balance = self
                .counter_slot(SlotTarget::House(payer), cost.counter)
                .ok_or(UiObservationError::InvalidReference)?;
            let minimum = self.rules.counters()[cost.counter.0 as usize].min;
            let affordable =
                (i128::from(balance) - i128::from(minimum)).max(0) / i128::from(cost.amount);
            available = available.min(usize::try_from(affordable).unwrap_or(usize::MAX));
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
                let index = slot.slot as usize;
                let lane = self.production.lanes.get(index)?.as_ref()?;
                if !matches!(lane.key, QueueKey::Entity(owner, _) if owner == slot) {
                    return None;
                }
                (index, order)
            }
            OperationId::HouseProduction { manager, order } => {
                let index = self.production.house_factories.lane(observer, manager)?;
                let lane = self.production.lanes.get(index)?.as_ref()?;
                if lane.key != QueueKey::House(observer, manager) {
                    return None;
                }
                (index, order)
            }
            OperationId::EntityCast { .. } => return None,
        };
        let lane = self.production.lanes.get(index)?.as_ref()?;
        // IDs increase globally and orders are appended or removed without reordering.
        let position = lane
            .orders
            .binary_search_by_key(&order_id, |order| order.id)
            .ok()?;
        let order = lane.orders.get(position)?;
        let record = self.operation_store.record(order.operation);
        let cast = if order.casting {
            self.queued_cast_id(order.factory, index, order.id)
                .and_then(|cast| self.registry.id(order.factory).map(|entity| (entity, cast)))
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
                {
                    return Err(UiObservationError::InvalidReference);
                }
                (QueueKey::Entity(slot, manager), Some(slot.slot as usize))
            }
            UiQueueRef::House { .. } => {
                if def.scope.unwrap_or(Scope::Entity) != Scope::House {
                    return Err(UiObservationError::Unsupported);
                }
                (
                    QueueKey::House(observer, manager),
                    self.production.house_factories.lane(observer, manager),
                )
            }
        };
        let mut result = UiProductionQueue {
            key,
            capacity: def.capacity.unwrap_or(1),
            orders: Vec::new(),
        };
        let Some(lane) = index
            .and_then(|i| self.production.lanes.get(i))
            .and_then(Option::as_ref)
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
        for (index, order) in lane.orders.iter().enumerate() {
            let record = self.operation_store.record(order.operation);
            let assigned = match key {
                UiQueueRef::Entity { .. } => {
                    Some(index < concurrency && self.is_spatial(lane.factory))
                }
                UiQueueRef::House { .. } => {
                    if record.clock.is_some_and(|clock| clock.running()) {
                        Some(true)
                    } else if !self.is_alive_slot(order.factory)
                        || self.owner_slot(order.factory) != Some(observer)
                        || !self
                            .spatial_pose_slot(order.factory)
                            .is_some_and(|pose| pose.layer == Layer::Ground)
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
