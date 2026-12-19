// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Condition, Rules};
use crate::ActorSelector;
use engine_schema::{ValueInput, ValueOp};

pub(crate) fn actor_inputs_available(
    rules: &Rules,
    condition: Condition,
    available: &impl Fn(ActorSelector) -> bool,
) -> bool {
    match condition {
        Condition::HasStatus(actor, _)
        | Condition::LinkedSurface(actor, _)
        | Condition::ContentTag(actor, ..)
        | Condition::HasContents(actor)
        | Condition::OnLand(actor, _)
        | Condition::OnLayer(actor, _)
        | Condition::NavigationIdle(actor)
        | Condition::EntityAlive(actor)
        | Condition::HasTag { actor, .. }
        | Condition::TriggeredTimesGte(actor, ..) => available(actor),
        Condition::CanEnterContainer(a, b)
        | Condition::SameAlliance(a, b)
        | Condition::SameOwner(a, b) => available(a) && available(b),
        Condition::CompareValue { left, right, .. } => {
            let value = |input| match input {
                ValueInput::Integer(_) => true,
                ValueInput::Counter(actor, _) => available(actor),
                ValueInput::Expr(id) => rules.value_exprs.get(id.0 as usize).is_some_and(|expr| {
                    expr.ops.iter().all(|op| match *op {
                        ValueOp::HeightAboveSupport(actor)
                        | ValueOp::FieldLevel(actor, _)
                        | ValueOp::SiteLevel(actor, _)
                        | ValueOp::Contributors(actor)
                        | ValueOp::Hp(actor)
                        | ValueOp::MaxHp(actor)
                        | ValueOp::Counter(actor, _) => available(actor),
                        ValueOp::Distance(a, b) => available(a) && available(b),
                        _ => true,
                    })
                }),
            };
            value(left) && value(right)
        }
        _ => true,
    }
}
