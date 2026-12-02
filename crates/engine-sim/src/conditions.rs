// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, non-recursive evaluation of compiled condition expressions.
use super::{Condition, Event, Rules, Sim};
use engine_schema::ConditionId;

const MAX_VISITS: usize = 4096;

enum Work {
    Op(Condition),
    All(usize),
    Any(usize),
    Not,
}

fn expand(rules: &Rules, id: ConditionId, work: &mut Vec<Work>) -> bool {
    let Some(def) = rules.conditions.get(id.0 as usize) else {
        return false;
    };
    if let Some(op) = def.op {
        work.push(Work::Op(op));
    } else if let Some(id) = def.not {
        work.push(Work::Not);
        work.push(Work::Op(Condition::Ref(id)));
    } else {
        let (children, all) = if !def.all.is_empty() {
            (&def.all, true)
        } else {
            (&def.any, false)
        };
        if children.is_empty() || children.len() > MAX_VISITS.saturating_sub(work.len()) {
            return false;
        }
        work.push(if all {
            Work::All(children.len())
        } else {
            Work::Any(children.len())
        });
        work.extend(
            children
                .iter()
                .rev()
                .map(|&id| Work::Op(Condition::Ref(id))),
        );
    }
    true
}

pub(super) fn supported(
    rules: &Rules,
    op: Condition,
    primitive: &impl Fn(Condition) -> bool,
) -> bool {
    let mut work = vec![Work::Op(op)];
    let mut remaining = MAX_VISITS;
    while let Some(item) = work.pop() {
        if remaining == 0 {
            return false;
        }
        remaining -= 1;
        if let Work::Op(op) = item {
            match op {
                Condition::Ref(id) => {
                    if !expand(rules, id, &mut work) {
                        return false;
                    }
                }
                _ if !primitive(op)
                    || super::values::spend_condition_values(rules, op, &mut remaining)
                        .is_err() =>
                {
                    return false;
                }
                _ => {}
            }
        }
    }
    true
}

pub(super) fn evaluate(sim: &Sim, event: Event, id: ConditionId) -> bool {
    let mut remaining = MAX_VISITS;
    evaluate_bounded(sim, event, id, &mut remaining).unwrap_or(false)
}

pub(super) fn evaluate_bounded(
    sim: &Sim,
    event: Event,
    id: ConditionId,
    remaining: &mut usize,
) -> Result<bool, ()> {
    evaluate_impl(sim, event, id, remaining, &mut Scratch::default(), false)
}

#[derive(Default)]
pub(super) struct Scratch {
    work: Vec<Work>,
    values: Vec<bool>,
}

pub(super) fn evaluate_reusing(
    sim: &Sim,
    event: Event,
    id: ConditionId,
    remaining: &mut usize,
    scratch: &mut Scratch,
) -> Result<bool, ()> {
    evaluate_impl(sim, event, id, remaining, scratch, true)
}

fn evaluate_impl(
    sim: &Sim,
    event: Event,
    id: ConditionId,
    remaining: &mut usize,
    scratch: &mut Scratch,
    preserve_unused: bool,
) -> Result<bool, ()> {
    let work = &mut scratch.work;
    let values = &mut scratch.values;
    work.clear();
    values.clear();
    work.push(Work::Op(Condition::Ref(id)));
    let mut visits = 0;
    while let Some(item) = work.pop() {
        visits += 1;
        if visits > MAX_VISITS || *remaining == 0 {
            return Err(());
        }
        *remaining -= 1;
        match item {
            Work::Op(Condition::Ref(id)) => {
                if !expand(&sim.rules, id, work) {
                    return Err(());
                }
            }
            Work::Op(op) => {
                if preserve_unused {
                    if let Condition::CompareValue { left, right, .. } = op {
                        let left = sim.rules.value_exprs.get(left.0 as usize).ok_or(())?;
                        let right = sim.rules.value_exprs.get(right.0 as usize).ok_or(())?;
                        let cost = left.ops.len().checked_add(right.ops.len()).ok_or(())?;
                        *remaining = remaining.checked_sub(cost).ok_or(())?;
                    }
                } else {
                    super::values::spend_condition_values(&sim.rules, op, remaining)?;
                }
                values.push(sim.matches(event, op));
            }
            Work::Not => {
                let Some(value) = values.pop() else {
                    return Err(());
                };
                values.push(!value);
            }
            Work::All(count) | Work::Any(count) => {
                if count > values.len() {
                    return Err(());
                }
                let start = values.len() - count;
                let result = match item {
                    Work::All(_) => values[start..].iter().all(|&x| x),
                    _ => values[start..].iter().any(|&x| x),
                };
                values.truncate(start);
                values.push(result);
            }
        }
    }
    Ok(values.as_slice() == [true])
}
