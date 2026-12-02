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
    supported_list(rules, &[op], primitive)
}

pub(super) fn supported_list(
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
        supported_root(rules, &mut work, &mut remaining, primitive, false, None).is_ok()
    })
}

/// UI validation shares one caller-owned budget with subsequent evaluation.
pub(super) fn supported_list_bounded(
    rules: &Rules,
    roots: &[Condition],
    remaining: &mut usize,
    primitive: &impl Fn(Condition) -> bool,
) -> Result<(), bool> {
    if roots.len() > MAX_VISITS {
        return Err(false);
    }
    let mut work = Vec::new();
    for &root in roots {
        work.push(Work::Op(root));
        supported_root(rules, &mut work, remaining, primitive, true, None)?;
    }
    Ok(())
}

/// Profile a bounded UI validation once; `threshold` preserves frontier checks.
pub(super) struct UiValidationProfile {
    pub initial: usize,
    pub threshold: usize,
}
impl UiValidationProfile {
    fn observe(&mut self, remaining: usize, pending: usize) {
        self.threshold = self.threshold.max(self.initial - remaining + pending);
    }
}

pub(super) fn profile_ui_conditions(
    rules: &Rules,
    roots: &[Condition],
    remaining: &mut usize,
    primitive: &impl Fn(Condition) -> bool,
    profile: &mut UiValidationProfile,
) -> Result<(), bool> {
    if roots.len() > MAX_VISITS {
        return Err(false);
    }
    let mut work = Vec::new();
    for &root in roots {
        work.push(Work::Op(root));
        supported_root(rules, &mut work, remaining, primitive, true, Some(profile))?;
    }
    Ok(())
}

fn supported_root(
    rules: &Rules,
    work: &mut Vec<Work>,
    remaining: &mut usize,
    primitive: &impl Fn(Condition) -> bool,
    bound_frontier: bool,
    mut profile: Option<&mut UiValidationProfile>,
) -> Result<(), bool> {
    while let Some(item) = work.pop() {
        if *remaining == 0 {
            return Err(true);
        }
        *remaining -= 1;
        if let Some(profile) = &mut profile {
            profile.observe(*remaining, 0);
        }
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
                        if let Some(profile) = &mut profile {
                            profile.observe(*remaining, work.len().saturating_add(children));
                        }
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
                    if super::values::spend_condition_values(rules, op, remaining, false).is_err() {
                        return Err(true);
                    }
                    if let Some(profile) = &mut profile {
                        profile.observe(*remaining, 0);
                    }
                }
            }
        }
    }
    Ok(())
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
