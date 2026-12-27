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
        scale: Option<ValueExprId>,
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
            Self::Paid { mode, costs, .. } => Some(AbilityPayment {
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
    pub fn cost_scale(&self) -> Option<ValueExprId> {
        match self.payment {
            PaymentPlan::Free => None,
            PaymentPlan::Paid { scale, .. } => scale,
        }
    }

    /// Initial work has a payer but no target, damage context or area contact.
    /// Restrict prices to deterministic inputs that exist for every eligible factory.
    pub fn valid_cost_scale(&self, expressions: &[ValueExprDef], counters: &[CounterDef]) -> bool {
        let Some(id) = self.cost_scale() else {
            return true;
        };
        self.queue_manager.is_some()
            && self.charge_time.is_some_and(|t| t > 0)
            && self.cost_mode() == Some(CostMode::DuringCharge)
            && expressions.get(id.0 as usize).is_some_and(|expr| {
                expr.ops.iter().all(|op| match *op {
                    ValueOp::OwnedCount(ActorSelector::OwnerHouse, _)
                    | ValueOp::AllianceCount(_)
                    | ValueOp::Side(ActorSelector::OwnerHouse)
                    | ValueOp::Constant(_)
                    | ValueOp::Integer(_)
                    | ValueOp::IfGte
                    | ValueOp::Add
                    | ValueOp::Sub
                    | ValueOp::Mul
                    | ValueOp::Min
                    | ValueOp::Max
                    | ValueOp::PowInt
                    | ValueOp::Floor => true,
                    ValueOp::Counter(actor, counter) => {
                        counters.get(counter.0 as usize).is_some_and(|def| {
                            matches!(
                                (actor, def.scope),
                                (ActorSelector::OwnerHouse, Scope::House)
                                    | (ActorSelector::Global, Scope::Global)
                            )
                        })
                    }
                    _ => false,
                })
            })
    }

    pub fn costs(&self) -> &[AbilityCost] {
        self.payment.costs()
    }
    pub fn cost_mode(&self) -> Option<CostMode> {
        self.payment.first().map(|p| p.mode)
    }
}
