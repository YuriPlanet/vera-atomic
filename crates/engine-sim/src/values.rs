// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, allocation-free evaluation of compiled Q32.32 expressions.

use engine_schema::{ActorSelector, CounterComparison, ValueExprId, ValueOp};

use super::{Bucket, Condition, Event, Rules, Scope, Sim, SlotTarget};

const MAX_OPS: usize = 64;
const ONE: i128 = 1 << 32;

fn entity_actor(actor: ActorSelector) -> bool {
    matches!(
        actor,
        ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
    )
}

pub(super) fn value_supported(rules: &Rules, id: ValueExprId, allow_damage_context: bool) -> bool {
    let Some(definition) = rules.value_exprs.get(id.0 as usize) else {
        return false;
    };
    if definition.ops.len() > MAX_OPS {
        return false;
    }
    let mut count = 0usize;
    for op in &definition.ops {
        let operands = match *op {
            ValueOp::Constant(_) => 0,
            ValueOp::Hp(actor) | ValueOp::MaxHp(actor) if entity_actor(actor) => 0,
            ValueOp::Distance(first, second) if entity_actor(first) && entity_actor(second) => 0,
            ValueOp::Counter(actor, counter)
                if rules
                    .counters()
                    .get(counter.0 as usize)
                    .is_some_and(|counter| {
                        matches!(
                            (actor, counter.scope),
                            (
                                ActorSelector::Self_
                                    | ActorSelector::Source
                                    | ActorSelector::Target,
                                Scope::Entity
                            ) | (
                                ActorSelector::OwnerHouse | ActorSelector::CasterHouse,
                                Scope::House
                            ) | (ActorSelector::OwnerAlliance, Scope::Ally)
                                | (ActorSelector::Global, Scope::Global)
                        )
                    }) =>
            {
                0
            }
            ValueOp::Raw | ValueOp::Absorbed | ValueOp::Final if allow_damage_context => 0,
            ValueOp::Add
            | ValueOp::Sub
            | ValueOp::Mul
            | ValueOp::Div
            | ValueOp::Min
            | ValueOp::Max => 2,
            ValueOp::Clamp => 3,
            _ => return false,
        };
        let Some(remaining) = count.checked_sub(operands) else {
            return false;
        };
        count = remaining + 1;
    }
    count == 1
}

fn saturate(value: i128) -> i64 {
    value.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

fn integer_bits(value: i64) -> i64 {
    saturate(i128::from(value) * ONE)
}

pub(super) fn to_integer(bits: i64) -> i64 {
    bits / ONE as i64
}

fn binary(op: ValueOp, a: i64, b: i64) -> i64 {
    match op {
        ValueOp::Add => a.saturating_add(b),
        ValueOp::Sub => a.saturating_sub(b),
        ValueOp::Mul => saturate(i128::from(a) * i128::from(b) / ONE),
        ValueOp::Div if b != 0 => saturate(i128::from(a) * ONE / i128::from(b)),
        ValueOp::Div if a > 0 => i64::MAX,
        ValueOp::Div if a < 0 => i64::MIN,
        ValueOp::Div => 0,
        ValueOp::Min => a.min(b),
        ValueOp::Max => a.max(b),
        _ => unreachable!("only binary operators are evaluated here"),
    }
}

pub(super) fn spend_condition_values(
    rules: &Rules,
    condition: Condition,
    remaining: &mut usize,
) -> Result<(), ()> {
    if let Condition::CompareValue { left, right, .. } = condition {
        spend_value(rules, left, remaining)?;
        spend_value(rules, right, remaining)?;
    }
    Ok(())
}

pub(super) fn spend_value(rules: &Rules, id: ValueExprId, remaining: &mut usize) -> Result<(), ()> {
    let cost = rules.value_exprs.get(id.0 as usize).ok_or(())?.ops.len();
    if cost > *remaining {
        *remaining = 0;
        return Err(());
    }
    *remaining -= cost;
    Ok(())
}

impl Sim {
    pub(super) fn compare_values(
        &self,
        event: Event,
        left: ValueExprId,
        right: ValueExprId,
        comparison: CounterComparison,
    ) -> bool {
        self.eval_value(event, left)
            .zip(self.eval_value(event, right))
            .is_some_and(|(a, b)| match comparison {
                CounterComparison::Greater => a > b,
                CounterComparison::GreaterOrEqual => a >= b,
                CounterComparison::Less => a < b,
            })
    }

    pub(super) fn eval_value(&self, event: Event, id: ValueExprId) -> Option<i64> {
        let definition = self.rules.value_exprs.get(id.0 as usize)?;
        if definition.ops.len() > MAX_OPS {
            return None;
        }
        let mut stack = [0i64; MAX_OPS];
        let mut len = 0usize;
        for &op in &definition.ops {
            let value = match op {
                ValueOp::Constant(bits) => bits,
                ValueOp::Hp(actor) | ValueOp::MaxHp(actor) => {
                    let SlotTarget::Entity(entity) = self.actor_target(event, actor)? else {
                        return None;
                    };
                    let hp = match op {
                        ValueOp::Hp(_) => *self.entities.health.get(entity.slot)?,
                        _ => {
                            self.rules.templates()[self.template_slot(entity)?.0 as usize].max_hp?
                        }
                    };
                    integer_bits(hp)
                }
                ValueOp::Counter(actor, id) => {
                    integer_bits(self.counter_slot(self.actor_target(event, actor)?, id)?)
                }
                ValueOp::Distance(first, second) => {
                    let (SlotTarget::Entity(a), SlotTarget::Entity(b)) = (
                        self.actor_target(event, first)?,
                        self.actor_target(event, second)?,
                    ) else {
                        return None;
                    };
                    let a = self.position_slot(a)?;
                    let b = self.position_slot(b)?;
                    let dx = (i128::from(a.x.to_bits()) - i128::from(b.x.to_bits())).unsigned_abs();
                    let dy = (i128::from(a.y.to_bits()) - i128::from(b.y.to_bits())).unsigned_abs();
                    let squared = (dx * dx).saturating_add(dy * dy);
                    squared.isqrt().min(i64::MAX as u128) as i64
                }
                ValueOp::Raw | ValueOp::Absorbed | ValueOp::Final => {
                    if !self.damage.context_active
                        || !matches!(event.bucket, Some(Bucket::Damage(_)))
                    {
                        return None;
                    }
                    integer_bits(match op {
                        ValueOp::Raw => self.damage.raw,
                        ValueOp::Absorbed => self.damage.absorbed,
                        _ => self.damage.remaining,
                    })
                }
                ValueOp::Clamp => {
                    len = len.checked_sub(3)?;
                    let [value, low, high] = [stack[len], stack[len + 1], stack[len + 2]];
                    if low > high {
                        return None;
                    }
                    value.clamp(low, high)
                }
                ValueOp::Add
                | ValueOp::Sub
                | ValueOp::Mul
                | ValueOp::Div
                | ValueOp::Min
                | ValueOp::Max => {
                    len = len.checked_sub(2)?;
                    binary(op, stack[len], stack[len + 1])
                }
            };
            stack[len] = value;
            len += 1;
        }
        (len == 1).then_some(stack[0])
    }
}
