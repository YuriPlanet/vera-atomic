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
            trigger.target.event(trigger.shooter, Some(house)),
            budget,
        )
    }

    pub(super) fn weapon_can_pay(
        &self,
        shooter: SlotHandle,
        ability: AbilityId,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let def = &self.rules.abilities[ability.0 as usize];
        let Some(cost) = def.costs().first().copied() else {
            return Ok(true);
        };
        if def.cost_mode() != Some(CostMode::Prepay) && !self.weapon_is_immediate(shooter, ability)
        {
            return Ok(true);
        }
        spend(budget)?;
        Ok(self.can_fund_ability(ability, self.resolve_ability_payer(shooter, ability), cost))
    }

    // The caller has already checked that the ability is mounted on this live template.
    pub(super) fn weapon_is_immediate(&self, shooter: SlotHandle, ability: AbilityId) -> bool {
        let def = &self.rules.abilities[ability.0 as usize];
        let affordable = def.costs().first().copied().is_none_or(|cost| {
            def.cost_mode() != Some(CostMode::DuringCharge)
                || self.can_fund_ability(
                    ability,
                    self.resolve_ability_payer(shooter, ability),
                    cost,
                )
        });
        def.search_area.is_some()
            && def.burst == 1
            && def.activation.sustain.is_none()
            && def.immediate_effect()
            && affordable
    }

    pub(super) fn weapon_start_allowed(
        &self,
        ability: AbilityId,
        event: Event,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let def = &self.rules.abilities[ability.0 as usize];
        if let [engine_schema::EffectOp::SpawnEntity(template)] = def.effects.as_slice()
            && let Some(q) = self.launch_queue(*template)
            && let Some(source) = event.source
            && self.local_queue_free(source, q) == 0
        {
            return Ok(false);
        }
        if self.rules.abilities[ability.0 as usize]
            .start_conditions
            .is_empty()
        {
            return Ok(true);
        }
        self.ability_start_conditions_checked(ability, event, budget)
    }
}

impl ForceTarget {
    /// Preserve the bound input through acquisition, admission and each burst commit.
    pub(super) fn event(self, shooter: SlotHandle, house: Option<HouseId>) -> Event {
        Event {
            bucket: None,
            subject: SlotTarget::Entity(shooter),
            source: Some(shooter),
            caster_house: house,
            target: match self {
                ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => Some(target),
                ForceTarget::Cell(_) | ForceTarget::Surface(_) => None,
            },
            target_cell: match self {
                ForceTarget::Cell(cell) => Some(cell),
                ForceTarget::Surface(target) => Some(target.node.cell),
                _ => None,
            },
            target_surface: match self {
                ForceTarget::Surface(target) => Some(target),
                _ => None,
            },
            depth: 0,
            sequence_parent: None,
        }
    }
}
