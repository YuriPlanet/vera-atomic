// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AbilityPayment {
    pub mode: CostMode,
    pub cost: AbilityCost,
}
impl AbilityDef {
    pub fn cost(&self) -> Option<AbilityCost> {
        self.payment.map(|p| p.cost)
    }
    pub fn cost_mode(&self) -> Option<CostMode> {
        self.payment.map(|p| p.mode)
    }
}
