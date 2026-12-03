// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared per-shot gate and counter payer selection.
use super::*;

impl Sim {
    pub(crate) fn weapon_payer(
        &self,
        shooter: SlotHandle,
        ability: AbilityId,
    ) -> Option<SlotTarget> {
        let cost = self.rules.abilities[ability.0 as usize].cost?;
        match self.rules.counters()[cost.counter.0 as usize].scope {
            Scope::House => self.owner_slot(shooter).map(SlotTarget::House),
            Scope::Entity => Some(SlotTarget::Entity(shooter)),
            _ => None,
        }
    }

    pub(super) fn weapon_can_pay(
        &self,
        shooter: SlotHandle,
        ability: AbilityId,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let Some(cost) = self.rules.abilities[ability.0 as usize].cost else {
            return Ok(true);
        };
        spend(budget)?;
        let Some(target) = self.weapon_payer(shooter, ability) else {
            return Ok(false);
        };
        let Some(current) = self.counter_slot(target, cost.counter) else {
            return Ok(false);
        };
        let minimum = self.rules.counters()[cost.counter.0 as usize].min;
        Ok(i128::from(current) - i128::from(cost.amount) >= i128::from(minimum))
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
