// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    fn production_reject(&mut self, kind: ProductionDiagnosticKind) {
        self.production
            .diagnostics
            .push(ProductionDiagnostic { kind });
    }
    pub(crate) fn request_production(
        &mut self,
        house: HouseId,
        caster: EntityId,
        ability: AbilityId,
    ) -> Option<Event> {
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
        let template = self
            .template_slot(factory)
            .expect("registered live factory");
        if !self.rules.templates()[template.0 as usize]
            .abilities
            .contains(&ability)
        {
            self.production_reject(ProductionDiagnosticKind::AbilityNotMounted);
            return None;
        }
        let def = &self.rules.abilities[ability.0 as usize];
        if def.trigger_mode != Some(TriggerMode::Active) {
            self.production_reject(ProductionDiagnosticKind::Unsupported);
            return None;
        }
        if self.production.count >= MAX_ENTITIES {
            self.production_reject(ProductionDiagnosticKind::WorldQueueFull);
            return None;
        }
        let Some((payer, cost)) = self.production_candidate(factory, ability) else {
            let full = self
                .production_slots(factory, ability)
                .is_some_and(|(_, used, capacity)| used >= capacity);
            self.production_reject(if full {
                ProductionDiagnosticKind::QueueFull
            } else {
                ProductionDiagnosticKind::Unsupported
            });
            return None;
        };
        if let Some(AbilityCost { counter, amount }) = cost {
            let old = self
                .counter_slot(SlotTarget::House(payer), counter)
                .expect("validated house counter");
            if i128::from(old) - i128::from(amount)
                < i128::from(self.rules.counters()[counter.0 as usize].min)
            {
                self.production_reject(ProductionDiagnosticKind::InsufficientFunds);
                return None;
            }
        }
        let context = Event {
            bucket: None,
            subject: SlotTarget::Entity(factory),
            source: Some(factory),
            caster_house: Some(house),
            target: Some(factory),
            depth: 0,
            sequence_parent: None,
        };
        let remaining = &mut self.production.admission_work[house.0 as usize];
        let mut budget = *remaining;
        let allowed = def.start_conditions.iter().try_for_each(|&condition| {
            match self.target_condition(context, condition, &mut budget) {
                Ok(true) => Ok(()),
                Ok(false) => Err(ProductionDiagnosticKind::Unsupported),
                Err(()) => Err(ProductionDiagnosticKind::AdmissionWorkLimit),
            }
        });
        self.production.admission_work[house.0 as usize] = budget;
        if let Err(reason) = allowed {
            self.production_reject(reason);
            return None;
        }
        self.admit_production(factory, ability)
            .and_then(|(_, counter)| {
                counter.map(|counter| Event::counter(SlotTarget::House(payer), counter, 0))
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
