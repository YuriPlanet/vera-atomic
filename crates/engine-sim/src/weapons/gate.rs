// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared per-shot gate and counter payer selection.
use super::*;

impl Sim {
    pub(super) fn weapon_queue_available(
        &self,
        shooter: SlotHandle,
        ability: AbilityId,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        if self.rules.abilities[ability.0 as usize]
            .queue_manager
            .is_none()
        {
            return Ok(true);
        }
        spend(budget)?;
        Ok(self.production_global_slots() > 0
            && self
                .production_slots(shooter, ability)
                .is_some_and(|(_, used, capacity)| used < capacity))
    }

    pub(crate) fn weapon_start_condition_allowed(
        &self,
        operation: crate::operation_store::OperationHandle,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let Some(record) = self.operation_store.get(operation) else {
            return Ok(false);
        };
        let Some(trigger) = record.trigger.weapon() else {
            return Ok(false);
        };
        self.weapon_trigger_start_allowed(trigger, record.ability, record.initiator_house, budget)
    }

    pub(super) fn weapon_trigger_start_allowed(
        &self,
        trigger: crate::operation_store::WeaponTrigger,
        ability: AbilityId,
        house: HouseId,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        self.weapon_start_allowed(
            ability,
            Event {
                bucket: None,
                subject: SlotTarget::Entity(trigger.shooter),
                source: Some(trigger.shooter),
                caster_house: Some(house),
                target: match trigger.target {
                    ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                        Some(target)
                    }
                    ForceTarget::Cell(_) => None,
                },
                target_cell: match trigger.target {
                    ForceTarget::Cell(cell) => Some(cell),
                    _ => None,
                },
                depth: 0,
                sequence_parent: None,
            },
            budget,
        )
    }

    pub(super) fn weapon_can_pay(
        &self,
        shooter: SlotHandle,
        ability: AbilityId,
        weapon_index: u32,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let def = &self.rules.abilities[ability.0 as usize];
        let Some(cost) = def.cost else {
            return Ok(true);
        };
        if def.cost_mode.unwrap_or(CostMode::Prepay) != CostMode::Prepay
            && !self.weapon_is_immediate(shooter, weapon_index, ability)
        {
            return Ok(true);
        }
        spend(budget)?;
        Ok(self.operation_payment_allowed(self.resolve_ability_payer(shooter, ability), cost))
    }

    pub(super) fn weapon_is_immediate(
        &self,
        shooter: SlotHandle,
        index: u32,
        ability: AbilityId,
    ) -> bool {
        let Some(template) = self.template_slot(shooter) else {
            return false;
        };
        let Some(slot) = self.rules.templates()[template.0 as usize]
            .weapon_slots
            .get(index as usize)
            .and_then(|id| self.rules.weapon_slots.get(id.0 as usize))
        else {
            return false;
        };
        let def = &self.rules.abilities[ability.0 as usize];
        let affordable = def.cost.is_none_or(|cost| {
            def.cost_mode.unwrap_or(CostMode::Prepay) != CostMode::DuringCharge
                || self
                    .operation_payment_allowed(self.resolve_ability_payer(shooter, ability), cost)
        });
        slot.ability == Some(ability)
            && def.charge_time.unwrap_or(0) == 0
            && def.cast_steps.is_empty()
            && def.queue_manager.is_none()
            && def.produce_entity.is_none()
            && affordable
    }

    pub(super) fn weapon_start_allowed(
        &self,
        ability: AbilityId,
        event: Event,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        if self.rules.abilities[ability.0 as usize]
            .start_conditions
            .is_empty()
        {
            return Ok(true);
        }
        self.ability_start_conditions_checked(ability, event, budget)
    }
}
