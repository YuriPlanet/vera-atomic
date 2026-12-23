// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AbilityPayment {
    pub mode: CostMode,
    pub cost: AbilityCost,
}

pub(crate) const MAX_COSTS: usize = 16;

/// The counter scope determines the account. An entity account, if present,
/// must be first so its generation remains indexed until the order retires.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum PaymentPlan {
    #[default]
    Free,
    Paid {
        mode: CostMode,
        costs: Vec<AbilityCost>,
    },
}
impl PaymentPlan {
    pub fn costs(&self) -> &[AbilityCost] {
        match self {
            Self::Free => &[],
            Self::Paid { costs, .. } => costs,
        }
    }
    pub fn first(&self) -> Option<AbilityPayment> {
        match self {
            Self::Free => None,
            Self::Paid { mode, costs } => Some(AbilityPayment {
                mode: *mode,
                cost: *costs.first()?,
            }),
        }
    }
    pub(crate) fn key(cost: &AbilityCost, counters: &[CounterDef]) -> (bool, u32) {
        let local = counters
            .get(cost.counter.0 as usize)
            .is_some_and(|c| c.scope == Scope::Entity);
        (!local, cost.counter.0)
    }
}
impl AbilityDef {
    pub fn costs(&self) -> &[AbilityCost] {
        self.payment.costs()
    }
    pub fn cost_mode(&self) -> Option<CostMode> {
        self.payment.first().map(|p| p.mode)
    }
}
