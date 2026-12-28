// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, non-recursive evaluation of compiled condition expressions.
use super::{Condition, Event, Rules, Sim};
use engine_math::mix_u64;
use engine_schema::{AbilityId, ConditionId};

mod actor_scope;
mod ui;
pub(crate) use actor_scope::actor_inputs_available;
pub(crate) use ui::{UiButtonValidation, UiConditions};

const MAX_VISITS: usize = 4096;

pub(crate) fn passes_chance(frame: u64, event: Event, pct: i64, salt: u64) -> bool {
    let roll = (event_entropy(frame, event, salt) >> 32) as i64;
    roll * 100 < pct
}

/// Stable context entropy shared by deterministic random primitives.
pub(crate) fn event_entropy(frame: u64, event: Event, salt: u64) -> u64 {
    use super::SlotTarget;
    let handle =
        |entity: super::SlotHandle| (u64::from(entity.generation) << 32) | u64::from(entity.slot);
    let subject = match event.subject {
        SlotTarget::Entity(entity) => mix_u64(handle(entity) ^ 0x6ea9a72dd823b4a5),
        SlotTarget::House(id) => mix_u64(u64::from(id.0) | 0x100000000),
        SlotTarget::Ally(id) => mix_u64(u64::from(id.0) | 0x200000000),
        SlotTarget::Side(id) => mix_u64(u64::from(id.0) | 0x300000000),
        SlotTarget::Global => mix_u64(0x400000000),
    };
    let mut key = mix_u64(frame ^ salt.rotate_left(21)) ^ subject.rotate_left(17);
    if let Some(source) = event.source {
        key ^= mix_u64(handle(source)).rotate_left(31);
    }
    if let Some(target) = event.target {
        key ^= mix_u64(handle(target)).rotate_left(43);
    }
    if let Some(cell) = event.target_cell {
        let bits = (u64::from(cell.x as u32) << 32) | u64::from(cell.y as u32);
        key ^= mix_u64(bits ^ 0x743b364e33791c4d).rotate_left(53);
    }
    if let Some(target) = event.target_surface {
        let mut bits = u64::from(target.node.surface.0);
        bits = mix_u64(bits ^ u64::from(target.node.cell.x as u32).rotate_left(17));
        bits = mix_u64(bits ^ u64::from(target.node.cell.y as u32).rotate_left(29));
        bits = mix_u64(bits ^ target.position.x.to_bits() as u64);
        bits = mix_u64(bits ^ (target.position.y.to_bits() as u64).rotate_left(13));
        key ^= mix_u64(bits ^ 0x9e3779b97f4a7c15).rotate_left(59);
    }
    mix_u64(key)
}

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

pub(crate) fn supported(
    rules: &Rules,
    op: Condition,
    primitive: &impl Fn(Condition) -> bool,
) -> bool {
    supported_list(rules, &[op], primitive)
}

pub(crate) fn supported_list(
    rules: &Rules,
    roots: &[Condition],
    primitive: &impl Fn(Condition) -> bool,
) -> bool {
    if roots.len() > MAX_VISITS {
        return false;
    }
    let mut work = Vec::new();
    let mut remaining = MAX_VISITS;
    roots.iter().all(|&root| {
        work.push(Work::Op(root));
        supported_root(rules, &mut work, &mut remaining, primitive, false).is_ok()
    })
}

pub(crate) fn supported_list_bounded(
    rules: &Rules,
    roots: &[Condition],
    remaining: &mut usize,
    primitive: &impl Fn(Condition) -> bool,
) -> Result<(), bool> {
    visit_bounded(rules, roots, remaining, primitive)
}

/// Visit each primitive with the same expansion and frontier caps as validation.
pub(crate) fn visit_bounded(
    rules: &Rules,
    roots: &[Condition],
    remaining: &mut usize,
    mut primitive: impl FnMut(Condition) -> bool,
) -> Result<(), bool> {
    if roots.len() > MAX_VISITS {
        return Err(false);
    }
    let mut work = Vec::new();
    for &root in roots {
        work.push(Work::Op(root));
        supported_root(rules, &mut work, remaining, &mut primitive, true)?;
    }
    Ok(())
}

pub(crate) fn ability_start_conditions_supported(rules: &Rules, ability: AbilityId) -> bool {
    rules.abilities.get(ability.0 as usize).is_some_and(|def| {
        supported_list(rules, &def.start_conditions, &|op| {
            super::target_filter::condition_supported(rules, op)
        })
    })
}

impl Sim {
    /// Use the admission snapshot once. Later posture changes can neither shorten
    /// nor restart an operation, even if it is waiting for funds.
    pub(crate) fn sampled_charge_duration(
        &self,
        ability: AbilityId,
        event: Event,
        budget: &mut usize,
    ) -> Result<u64, ()> {
        let def = self.rules.abilities.get(ability.0 as usize).ok_or(())?;
        if let Some(gate) = def.activation.charge_condition
            && !self.target_condition(event, gate, budget)?
        {
            return Ok(0);
        }
        Ok(def.charge_time.unwrap_or(0) as u64)
    }

    pub(crate) fn ability_start_conditions_checked(
        &self,
        ability: AbilityId,
        event: Event,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let def = self.rules.abilities.get(ability.0 as usize).ok_or(())?;
        for &condition in &def.start_conditions {
            if !self.target_condition(event, condition, budget)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn supported_root(
    rules: &Rules,
    work: &mut Vec<Work>,
    remaining: &mut usize,
    mut primitive: impl FnMut(Condition) -> bool,
    bound_frontier: bool,
) -> Result<(), bool> {
    while let Some(item) = work.pop() {
        *remaining = remaining.checked_sub(1).ok_or(true)?;
        if let Work::Op(op) = item {
            match op {
                Condition::Ref(id) => {
                    if bound_frontier && let Some(def) = rules.conditions.get(id.0 as usize) {
                        let children = if def.op.is_some() {
                            1
                        } else if def.not.is_some() {
                            2
                        } else if !def.all.is_empty() {
                            def.all.len().saturating_add(1)
                        } else {
                            def.any.len().saturating_add(1)
                        };
                        if work.len().saturating_add(children) > *remaining {
                            return Err(true);
                        }
                    }
                    if !expand(rules, id, work) {
                        return Err(false);
                    }
                }
                _ => {
                    if !primitive(op) {
                        return Err(false);
                    }
                    super::values::spend_condition_values(rules, op, remaining, false)
                        .map_err(|()| true)?;
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn evaluate(sim: &Sim, event: Event, id: ConditionId) -> bool {
    let mut remaining = MAX_VISITS;
    evaluate_bounded(sim, event, id, &mut remaining).unwrap_or(false)
}

pub(crate) fn evaluate_bounded(
    sim: &Sim,
    event: Event,
    id: ConditionId,
    remaining: &mut usize,
) -> Result<bool, ()> {
    evaluate_impl(sim, event, id, remaining, &mut Scratch::default(), false)
}

#[derive(Default)]
pub(crate) struct Scratch {
    work: Vec<Work>,
    values: Vec<bool>,
}

pub(crate) fn evaluate_reusing(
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
                sim.spend_condition_work(event, op, remaining, preserve_unused)?;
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
