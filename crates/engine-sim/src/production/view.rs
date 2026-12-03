// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::ui_view::{
    UiObservationError, UiProductionOrder, UiProductionPhase, UiProductionQueue, UiProgress,
    UiQueueRef,
};

impl Sim {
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
            let assigned = match key {
                UiQueueRef::Entity { .. } => {
                    Some(index < concurrency && self.is_spatial(lane.factory))
                }
                UiQueueRef::House { .. } => {
                    if order.clock.is_some_and(|clock| clock.running()) {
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
            let progress = order
                .clock
                .map(|clock| UiProgress::from_clock(clock, self.frame));
            let phase = match order.clock {
                _ if order.held => UiProductionPhase::Paused,
                None => UiProductionPhase::Queued,
                Some(_) if assigned == Some(false) => UiProductionPhase::Paused,
                Some(_) if order.retry_due.is_some() => UiProductionPhase::WaitingExit,
                Some(clock) if clock.is_complete(self.frame) => UiProductionPhase::Ready,
                Some(clock) if !clock.running() => UiProductionPhase::Paused,
                Some(_) => UiProductionPhase::Charging,
            };
            result.orders.push(UiProductionOrder {
                held: order.held,
                waiting_for_funds: order.waiting_for_funds,
                id: order.id,
                ability: order.ability,
                progress,
                phase,
                assigned,
            });
        }
        Ok(result)
    }
}
