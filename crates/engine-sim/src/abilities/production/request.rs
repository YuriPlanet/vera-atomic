// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::operations::{AdmissionOrder, AdmissionResult};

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
        Ok(self
            .observe_production_denial(observer, entity, ability, remaining)?
            .is_none())
    }

    /// Uses the manual command's admission path without touching simulation budgets.
    pub fn observe_production_denial(
        &self,
        observer: HouseId,
        entity: EntityId,
        ability: AbilityId,
        remaining: &mut usize,
    ) -> Result<Option<ProductionDiagnosticKind>, crate::UiObservationError> {
        let factory = self.ui_owned(observer, entity)?;
        if self.rules.abilities.get(ability.0 as usize).is_none() {
            return Err(crate::UiObservationError::InvalidReference);
        }
        match self.manual_production_check(
            observer,
            factory,
            ability,
            remaining,
            AdmissionOrder::PaymentFirst,
        ) {
            Err(ProductionDiagnosticKind::AdmissionWorkLimit) => {
                Err(crate::UiObservationError::BudgetExceeded)
            }
            result => Ok(result.err()),
        }
    }

    pub(crate) fn manual_production_check(
        &self,
        house: HouseId,
        factory: SlotHandle,
        ability: AbilityId,
        remaining: &mut usize,
        order: AdmissionOrder,
    ) -> Result<(), ProductionDiagnosticKind> {
        use ProductionDiagnosticKind as Denied;
        if self.orders_blocked(factory) {
            return Err(Denied::InvalidFactory);
        }
        let template = self.template_slot(factory).ok_or(Denied::InvalidFactory)?;
        if !self.rules.templates()[template.0 as usize]
            .abilities
            .contains(&ability)
        {
            return Err(Denied::AbilityNotMounted);
        }
        let def = &self.rules.abilities[ability.0 as usize];
        if !def
            .activation
            .triggers
            .is_some_and(TriggerMode::allows_active)
        {
            return Err(Denied::Unsupported);
        }
        if self.production_global_slots() == 0 {
            return Err(Denied::WorldQueueFull);
        }
        let Some(candidate) = self.production_candidate(factory, ability) else {
            if self.product_order_capacity(house, ability) == 0 {
                return Err(Denied::ProductLimit);
            }
            if let Some((_, used, capacity)) = self.production_slots(factory, ability)
                && used >= capacity
            {
                let manager = &self.rules.queue_managers
                    [def.queue_manager.expect("production slots").0 as usize];
                if capacity < usize::from(manager.capacity) {
                    return Err(Denied::ServiceFull);
                }
                return Err(Denied::QueueFull);
            }
            return Err(Denied::Unsupported);
        };
        let request = crate::operations::OperationAdmission {
            ability,
            event: Event {
                bucket: None,
                subject: SlotTarget::Entity(factory),
                source: Some(factory),
                caster_house: Some(house),
                target: Some(factory),
                target_cell: None,
                target_surface: None,
                depth: 0,
                sequence_parent: None,
            },
            payment: candidate.cost.map(|cost| (candidate.payer, cost)),
            payment_work: false,
            order,
        };
        match self.check_operation_admission(request, remaining) {
            AdmissionResult::Allowed => Ok(()),
            AdmissionResult::InsufficientFunds => Err(Denied::InsufficientFunds),
            AdmissionResult::ConditionDenied => Err(Denied::ConditionDenied),
            AdmissionResult::WorkLimit => Err(Denied::AdmissionWorkLimit),
        }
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
    ) -> Option<(OperationId, OperationHandle)> {
        if house.0 as usize >= self.houses.len() {
            self.production_reject(ProductionDiagnosticKind::InvalidHouse);
            return None;
        }
        let Some(factory) = self.registry.get(caster) else {
            self.production_reject(ProductionDiagnosticKind::InvalidFactory);
            return None;
        };
        if self.owner_slot(factory) != Some(house) {
            self.production_reject(ProductionDiagnosticKind::NotOwner);
            return None;
        }
        let mut remaining = self.operation_store.admission_work[house.0 as usize];
        let result = self.manual_production_check(
            house,
            factory,
            ability,
            &mut remaining,
            AdmissionOrder::PaymentFirst,
        );
        self.operation_store.admission_work[house.0 as usize] = remaining;
        if let Err(reason) = result {
            self.production_reject(reason);
            return None;
        }
        let key = if RECEIPT || self.presentation.is_some() {
            self.production_slots(factory, ability)
                .map(|(key, _, _)| key)
        } else {
            None
        };
        let admitted = self.admit_production(factory, ability, TriggerContext::Manual)?;
        let id = admitted.id;
        key.map(|key| {
            (
                match key {
                    QueueKey::Entity(_, _) => OperationId::EntityProduction {
                        entity: caster,
                        order: id,
                    },
                    QueueKey::House(_, manager) => {
                        OperationId::HouseProduction { manager, order: id }
                    }
                },
                admitted.operation,
            )
        })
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
