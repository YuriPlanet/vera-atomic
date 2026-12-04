// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared per-shot gate and counter payer selection.
use super::*;

impl Sim {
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
        Ok(self.operation_payment_allowed(self.resolve_ability_payer(shooter, ability), cost))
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
