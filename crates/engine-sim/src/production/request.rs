// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::operations::{AdmissionOrder, AdmissionResult, OperationAdmission};

impl Sim {
    /// Inspect one factory's current admission using a caller-owned work budget.
    /// The observer identity must be bound by the trusted input/presentation entry.
    pub fn observe_production_admission(
        &self,
        observer: HouseId,
        entity: EntityId,
        ability: AbilityId,
        remaining: &mut usize,
    ) -> Result<bool, crate::UiObservationError> {
        let factory = self.ui_owned(observer, entity)?;
        let def = self
            .rules
            .abilities
            .get(ability.0 as usize)
            .ok_or(crate::UiObservationError::InvalidReference)?;
        let template = self
            .template_slot(factory)
            .ok_or(crate::UiObservationError::InvalidEntity)?;
        if !self.rules.templates()[template.0 as usize]
            .abilities
            .contains(&ability)
            || !def.trigger_mode.is_some_and(TriggerMode::allows_active)
        {
            return Ok(false);
        }
        let Some(candidate) = self.production_candidate(factory, ability) else {
            return Ok(false);
        };
        if !self.production_can_pay(candidate.payer, candidate.cost) {
            return Ok(false);
        }
        self.production_start_conditions(observer, factory, ability, remaining)
            .map_err(|()| crate::UiObservationError::BudgetExceeded)
    }

    fn production_can_pay(&self, payer: Option<PayerAccount>, cost: Option<AbilityCost>) -> bool {
        cost.is_none_or(|cost| self.operation_payment_allowed(payer, cost))
    }

    fn production_start_conditions(
        &self,
        house: HouseId,
        factory: SlotHandle,
        ability: AbilityId,
        remaining: &mut usize,
    ) -> Result<bool, ()> {
        let context = Event {
            bucket: None,
            subject: SlotTarget::Entity(factory),
            source: Some(factory),
            caster_house: Some(house),
            target: Some(factory),
            target_cell: None,
            depth: 0,
            sequence_parent: None,
        };
        self.ability_start_conditions_checked(ability, context, remaining)
    }

    pub(crate) fn check_request_admission(
        &mut self,
        house: HouseId,
        caster: SlotHandle,
        ability: AbilityId,
        target: Option<SlotHandle>,
        payment: Option<(Option<PayerAccount>, AbilityCost)>,
        order: AdmissionOrder,
    ) -> AdmissionResult {
        let mut budget = self.production.admission_work[house.0 as usize];
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(caster),
            source: Some(caster),
            caster_house: Some(house),
            target,
            target_cell: None,
            depth: 0,
            sequence_parent: None,
        };
        let result = self.check_operation_admission(
            OperationAdmission {
                ability,
                event,
                payment,
                payment_work: false,
                order,
            },
            &mut budget,
        );
        self.production.admission_work[house.0 as usize] = budget;
        result
    }

    fn production_reject(&mut self, kind: ProductionDiagnosticKind) {
        self.production
            .diagnostics
            .push(ProductionDiagnostic { kind });
    }

    /// The explicit player destination overrides the INI rally offset for this factory.
    pub fn factory_rally_point(&self, factory: EntityId) -> Option<CellCoord> {
        let factory = self.registry.get(factory)?;
        self.entities.rally_points.get(factory.slot).copied()
    }

    pub(crate) fn issue_rally(
        &mut self,
        house: HouseId,
        factories: &[SlotHandle],
        cell: CellCoord,
    ) {
        use ProductionDiagnosticKind as Rejection;
        if house.0 as usize >= self.houses.len() {
            return self.production_reject(Rejection::InvalidHouse);
        }
        if factories.is_empty() || factories.len() > MAX_ENTITIES {
            return self.production_reject(Rejection::InvalidFactory);
        }
        if self
            .map
            .as_ref()
            .and_then(|map| map.cell(cell))
            .is_none_or(|terrain| !terrain.allows_surface(1))
        {
            return self.production_reject(Rejection::InvalidRallyTarget);
        }
        for &factory in factories {
            let Some(template) = self.template_slot(factory) else {
                return self.production_reject(Rejection::InvalidFactory);
            };
            if self.owner_slot(factory) != Some(house) {
                return self.production_reject(Rejection::NotOwner);
            }
            let has_queue = self.rules.templates()[template.0 as usize]
                .abilities
                .iter()
                .any(|id| self.rules.abilities[id.0 as usize].queue_manager.is_some());
            if !has_queue || !self.is_spatial(factory) || self.topology_blueprint_pending(factory) {
                return self.production_reject(Rejection::InvalidFactory);
            }
        }
        for factory in factories {
            self.entities.rally_points.insert(factory.slot, cell);
        }
    }

    pub(crate) fn request_production<const RECEIPT: bool>(
        &mut self,
        house: HouseId,
        caster: EntityId,
        ability: AbilityId,
    ) -> (Option<Event>, Option<OperationId>) {
        if house.0 as usize >= self.houses.len() {
            self.production_reject(ProductionDiagnosticKind::InvalidHouse);
            return (None, None);
        }
        let Some(factory) = self.registry.get(caster) else {
            self.production_reject(ProductionDiagnosticKind::InvalidFactory);
            return (None, None);
        };
        if self.owner_slot(factory) != Some(house) {
            self.production_reject(ProductionDiagnosticKind::NotOwner);
            return (None, None);
        }
        let template = self
            .template_slot(factory)
            .expect("registered live factory");
        if !self.rules.templates()[template.0 as usize]
            .abilities
            .contains(&ability)
        {
            self.production_reject(ProductionDiagnosticKind::AbilityNotMounted);
            return (None, None);
        }
        let def = &self.rules.abilities[ability.0 as usize];
        if !def.trigger_mode.is_some_and(TriggerMode::allows_active) {
            self.production_reject(ProductionDiagnosticKind::Unsupported);
            return (None, None);
        }
        if self.production.count >= MAX_ENTITIES {
            self.production_reject(ProductionDiagnosticKind::WorldQueueFull);
            return (None, None);
        }
        let Some(candidate) = self.production_candidate(factory, ability) else {
            let full = self
                .production_slots(factory, ability)
                .is_some_and(|(_, used, capacity)| used >= capacity);
            self.production_reject(if full {
                ProductionDiagnosticKind::QueueFull
            } else {
                ProductionDiagnosticKind::Unsupported
            });
            return (None, None);
        };
        let allowed = self.check_request_admission(
            house,
            factory,
            ability,
            Some(factory),
            candidate.cost.map(|cost| (candidate.payer, cost)),
            AdmissionOrder::PaymentFirst,
        );
        match allowed {
            AdmissionResult::Allowed => {}
            AdmissionResult::InsufficientFunds => {
                self.production_reject(ProductionDiagnosticKind::InsufficientFunds);
                return (None, None);
            }
            AdmissionResult::ConditionDenied => {
                self.production_reject(ProductionDiagnosticKind::Unsupported);
                return (None, None);
            }
            AdmissionResult::WorkLimit => {
                self.production_reject(ProductionDiagnosticKind::AdmissionWorkLimit);
                return (None, None);
            }
        }
        let key = if RECEIPT {
            self.production_slots(factory, ability)
                .map(|(key, _, _)| key)
        } else {
            None
        };
        let Some(ProductionAdmission {
            id,
            changed: counter,
            ..
        }) = self.admit_production(factory, ability, TriggerContext::Manual)
        else {
            return (None, None);
        };
        let operation = key.map(|key| match key {
            QueueKey::Entity(_, _) => OperationId::EntityProduction {
                entity: caster,
                order: id,
            },
            QueueKey::House(_, manager) => OperationId::HouseProduction { manager, order: id },
        });
        (
            counter.map(|(payer, counter)| Event::counter(payer.target(), counter, 0)),
            operation,
        )
    }
    pub(crate) fn request_cancel_production(
        &mut self,
        house: HouseId,
        factory: EntityId,
        order: ProductionOrderId,
    ) {
        if house.0 as usize >= self.houses.len() {
            self.production_reject(ProductionDiagnosticKind::InvalidHouse);
            return;
        }
        let Some(factory) = self.registry.get(factory) else {
            self.production_reject(ProductionDiagnosticKind::InvalidFactory);
            return;
        };
        if self.owner_slot(factory) != Some(house) {
            self.production_reject(ProductionDiagnosticKind::NotOwner);
            return;
        }
        if !self.cancel_production(factory, order) {
            self.production_reject(ProductionDiagnosticKind::InvalidOrder);
        }
    }
    pub(crate) fn request_cancel_house_production(
        &mut self,
        house: HouseId,
        manager: QueueManagerId,
        order: ProductionOrderId,
    ) {
        if house.0 as usize >= self.houses.len() {
            self.production_reject(ProductionDiagnosticKind::InvalidHouse);
        } else if !self.cancel_house_production(house, manager, order) {
            self.production_reject(ProductionDiagnosticKind::InvalidOrder);
        }
    }
}
