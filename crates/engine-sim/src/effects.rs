// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded resolution and capability checks for named effects.
use super::{Effect, Rules};
use engine_schema::EffectId;

/// Limit the length of a single named reference path independently of frame work.
pub(super) const MAX_REFERENCE_NODES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ResolvedEffect {
    Leaf(Effect),
    Sequence(EffectId),
}

pub(super) fn resolve_event(
    rules: &Rules,
    mut effect: Effect,
    budget: &mut usize,
) -> Result<ResolvedEffect, ()> {
    let mut visited = 0;
    while let Effect::Ref(id) = effect {
        visited += 1;
        if visited > MAX_REFERENCE_NODES {
            return Err(());
        }
        *budget = budget.checked_sub(1).ok_or(())?;
        let def = rules.effects.get(id.0 as usize).ok_or(())?;
        if !def.sequence.is_empty() {
            return Ok(ResolvedEffect::Sequence(id));
        }
        effect = def.op.ok_or(())?;
    }
    Ok(ResolvedEffect::Leaf(effect))
}

/// Check reachable leaves and the longest named path in linear graph work.
pub(super) fn event_supported(
    rules: &Rules,
    effects: &[Effect],
    primitive: &impl Fn(Effect, bool) -> bool,
) -> bool {
    if !effects
        .iter()
        .any(|effect| matches!(effect, Effect::Ref(_)))
    {
        return effects.iter().all(|&effect| primitive(effect, false));
    }
    // A shared node can be reached both directly and inside a sequence.
    let mut states = vec![0u8; rules.effects.len() * 2];
    let mut lengths = vec![0usize; states.len()];
    let mut stack = Vec::new();
    for &effect in effects.iter().rev() {
        if let Effect::Ref(root) = effect {
            stack.push((root, false, false));
        } else if !primitive(effect, false) {
            return false;
        }
    }
    while let Some((id, staged, finish)) = stack.pop() {
        let index = id.0 as usize * 2 + usize::from(staged);
        let Some(def) = rules.effects.get(id.0 as usize) else {
            return false;
        };
        if finish {
            let child_staged = staged || !def.sequence.is_empty();
            let mut longest = 0;
            if let Some(Effect::Ref(child)) = def.op {
                let Some(&length) = lengths.get(child.0 as usize * 2 + usize::from(child_staged))
                else {
                    return false;
                };
                longest = longest.max(length);
            }
            for child in &def.sequence {
                let Some(&length) = lengths.get(child.0 as usize * 2 + usize::from(child_staged))
                else {
                    return false;
                };
                longest = longest.max(length);
            }
            lengths[index] = longest + 1;
            if lengths[index] > MAX_REFERENCE_NODES {
                return false;
            }
            states[index] = 2;
            continue;
        }
        match states[index] {
            2 => continue,
            1 => return false,
            _ => states[index] = 1,
        }
        if def.op.is_some() == !def.sequence.is_empty() {
            return false;
        }
        let child_staged = staged || !def.sequence.is_empty();
        stack.push((id, staged, true));
        if let Some(op) = def.op {
            if let Effect::Ref(child) = op {
                stack.push((child, child_staged, false));
            } else if !primitive(op, child_staged) {
                return false;
            }
        }
        for &child in def.sequence.iter().rev() {
            stack.push((child, child_staged, false));
        }
    }
    true
}

pub(super) fn resolve_leaf(
    rules: &Rules,
    effect: Effect,
    budget: &mut usize,
) -> Result<Effect, ()> {
    match resolve_event(rules, effect, budget)? {
        ResolvedEffect::Leaf(effect) => Ok(effect),
        // Automatic weapon intents currently accept one prevalidated leaf only.
        ResolvedEffect::Sequence(_) => Err(()),
    }
}
