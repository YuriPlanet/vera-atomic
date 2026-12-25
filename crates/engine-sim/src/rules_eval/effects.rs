// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded resolution and capability checks for named effects.
use super::{Effect, Rules, RuntimeUnsupportedEffect};
use engine_schema::EffectId;

/// Limit the length of a single named reference path independently of frame work.
pub(crate) const MAX_REFERENCE_NODES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResolvedEffect {
    Leaf(Effect),
    Sequence(EffectId),
    Set(EffectId),
}
pub(crate) fn resolve_event(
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
        if !def.set.is_empty() {
            return Ok(ResolvedEffect::Set(id));
        }
        effect = def.op.ok_or(())?;
    }
    Ok(ResolvedEffect::Leaf(effect))
}

/// Reused only during initialization; states are reset for each event context.
#[derive(Default)]
pub(crate) struct EventValidation {
    states: Vec<u8>,
    lengths: Vec<usize>,
    touched: Vec<usize>,
    stack: Vec<(EffectId, bool, bool, bool, bool)>,
}

impl EventValidation {
    pub(crate) fn event_problem(
        &mut self,
        rules: &Rules,
        effects: &[Effect],
        primitive: &impl Fn(Effect, bool, bool) -> bool,
    ) -> Option<RuntimeUnsupportedEffect> {
        use RuntimeUnsupportedEffect::{Graph as EffectGraph, Operation as UnsupportedEffect};
        let Self {
            states,
            lengths,
            touched,
            stack,
        } = self;
        for index in touched.drain(..) {
            states[index] = 0;
        }
        stack.clear();
        // A node can be reached in a sequence, area or set independently.
        if states.is_empty() {
            states.resize(rules.effects.len() * 8, 0);
            lengths.resize(states.len(), 0);
        }
        for &effect in effects.iter().rev() {
            match effect {
                Effect::Ref(root) => stack.push((root, false, false, false, false)),
                Effect::VisitOwned(_, _, child)
                | Effect::VisitContents(_, child)
                | Effect::VisitAttachmentHost(_, child)
                | Effect::VisitAttachments(_, child)
                | Effect::VisitLinks(_, _, child)
                | Effect::Distribute(_, _, _, _, child)
                | Effect::SearchArea(_, _, child) => {
                    if !primitive(effect, false, false) {
                        return Some(UnsupportedEffect {
                            operation: effect,
                            named: None,
                        });
                    }
                    stack.push((child, false, true, false, false));
                }
                Effect::SearchCells(_, _, child) => {
                    if !primitive(effect, false, false) {
                        return Some(UnsupportedEffect {
                            operation: effect,
                            named: None,
                        });
                    }
                    // Cell queries bind a cell, not an entity target. Like a Set,
                    // their children must remain within this atomic stage.
                    stack.push((child, false, false, true, false));
                }
                Effect::ChooseWeighted(id) => {
                    if !primitive(effect, false, false) {
                        return Some(UnsupportedEffect {
                            operation: effect,
                            named: None,
                        });
                    }
                    for choice in rules.weighted_choices[id.0 as usize].choices.iter().rev() {
                        stack.push((choice.effect, false, false, true, false));
                    }
                }
                _ if !primitive(effect, false, false) => {
                    return Some(UnsupportedEffect {
                        operation: effect,
                        named: None,
                    });
                }
                _ => {}
            }
        }
        while let Some((id, staged, in_area, in_set, finish)) = stack.pop() {
            let index = id.0 as usize * 8
                + usize::from(staged) * 4
                + usize::from(in_area) * 2
                + usize::from(in_set);
            let Some(def) = rules.effects.get(id.0 as usize) else {
                return Some(EffectGraph(id));
            };
            if finish {
                let child_staged = staged || !def.sequence.is_empty();
                let mut longest = 0;
                let child = match def.op {
                    Some(Effect::Ref(child)) => Some((child, in_area, 0)),
                    Some(
                        Effect::VisitOwned(_, _, child)
                        | Effect::VisitContents(_, child)
                        | Effect::VisitAttachmentHost(_, child)
                        | Effect::VisitAttachments(_, child)
                        | Effect::VisitLinks(_, _, child)
                        | Effect::Distribute(_, _, _, _, child)
                        | Effect::SearchArea(_, _, child),
                    ) => Some((child, true, 1)),
                    _ => None,
                };
                if let Some((child, child_area, extra)) = child {
                    let child_index = child.0 as usize * 8
                        + usize::from(child_staged) * 4
                        + usize::from(child_area) * 2
                        + usize::from(in_set);
                    let Some(&length) = lengths.get(child_index) else {
                        return Some(EffectGraph(child));
                    };
                    longest = length + extra;
                }
                if let Some(Effect::SearchCells(_, _, child)) = def.op {
                    let child_index = child.0 as usize * 8
                        + usize::from(child_staged) * 4
                        + usize::from(in_area) * 2
                        + 1;
                    let Some(&length) = lengths.get(child_index) else {
                        return Some(EffectGraph(child));
                    };
                    longest = longest.max(length + 1);
                }
                if let Some(Effect::ChooseWeighted(choice)) = def.op {
                    for branch in &rules.weighted_choices[choice.0 as usize].choices {
                        let child_index = branch.effect.0 as usize * 8
                            + usize::from(child_staged) * 4
                            + usize::from(in_area) * 2
                            + 1;
                        let Some(&length) = lengths.get(child_index) else {
                            return Some(EffectGraph(branch.effect));
                        };
                        longest = longest.max(length);
                    }
                }
                for child in &def.sequence {
                    let child_index = child.0 as usize * 8
                        + usize::from(child_staged) * 4
                        + usize::from(in_area) * 2
                        + usize::from(in_set);
                    let Some(&length) = lengths.get(child_index) else {
                        return Some(EffectGraph(*child));
                    };
                    longest = longest.max(length);
                }
                for child in &def.set {
                    let child_index = child.0 as usize * 8
                        + usize::from(child_staged) * 4
                        + usize::from(in_area) * 2
                        + 1;
                    let Some(&length) = lengths.get(child_index) else {
                        return Some(EffectGraph(*child));
                    };
                    longest = longest.max(length);
                }
                lengths[index] = longest + 1;
                if lengths[index] > MAX_REFERENCE_NODES {
                    return Some(EffectGraph(id));
                }
                states[index] = 2;
                continue;
            }
            match states[index] {
                2 => continue,
                1 => return Some(EffectGraph(id)),
                _ => {
                    states[index] = 1;
                    touched.push(index);
                }
            }
            if usize::from(def.op.is_some())
                + usize::from(!def.sequence.is_empty())
                + usize::from(!def.set.is_empty())
                != 1
                || ((in_area || in_set) && !def.sequence.is_empty())
            {
                return Some(EffectGraph(id));
            }
            let child_staged = staged || !def.sequence.is_empty();
            stack.push((id, staged, in_area, in_set, true));
            if let Some(op) = def.op {
                match op {
                    Effect::Ref(child) => stack.push((child, child_staged, in_area, in_set, false)),
                    Effect::VisitOwned(_, _, child)
                    | Effect::VisitContents(_, child)
                    | Effect::VisitAttachmentHost(_, child)
                    | Effect::VisitAttachments(_, child)
                    | Effect::VisitLinks(_, _, child)
                    | Effect::Distribute(_, _, _, _, child)
                    | Effect::SearchArea(_, _, child) => {
                        if !primitive(op, child_staged, in_area) {
                            return Some(UnsupportedEffect {
                                operation: op,
                                named: Some(id),
                            });
                        }
                        stack.push((child, child_staged, true, in_set, false));
                    }
                    Effect::SearchCells(_, _, child) => {
                        if !primitive(op, child_staged, in_area) {
                            return Some(UnsupportedEffect {
                                operation: op,
                                named: Some(id),
                            });
                        }
                        stack.push((child, child_staged, in_area, true, false));
                    }
                    Effect::ChooseWeighted(choice) => {
                        if !primitive(op, child_staged, in_area) {
                            return Some(UnsupportedEffect {
                                operation: op,
                                named: Some(id),
                            });
                        }
                        for branch in rules.weighted_choices[choice.0 as usize]
                            .choices
                            .iter()
                            .rev()
                        {
                            stack.push((branch.effect, child_staged, in_area, true, false));
                        }
                    }
                    _ if !primitive(op, child_staged, in_area) => {
                        return Some(UnsupportedEffect {
                            operation: op,
                            named: Some(id),
                        });
                    }
                    _ => {}
                }
            }
            for &child in def.sequence.iter().rev() {
                stack.push((child, child_staged, in_area, in_set, false));
            }
            for &child in def.set.iter().rev() {
                stack.push((child, child_staged, in_area, true, false));
            }
        }
        for &effect in effects {
            if let Effect::VisitOwned(_, _, child)
            | Effect::VisitContents(_, child)
            | Effect::VisitAttachmentHost(_, child)
            | Effect::VisitAttachments(_, child)
            | Effect::VisitLinks(_, _, child)
            | Effect::Distribute(_, _, _, _, child)
            | Effect::SearchArea(_, _, child) = effect
            {
                let index = child.0 as usize * 8 + 2;
                if lengths
                    .get(index)
                    .is_none_or(|&length| length >= MAX_REFERENCE_NODES)
                {
                    return Some(EffectGraph(child));
                }
            }
            if let Effect::SearchCells(_, _, child) = effect {
                let index = child.0 as usize * 8 + 1;
                if lengths
                    .get(index)
                    .is_none_or(|&length| length >= MAX_REFERENCE_NODES)
                {
                    return Some(EffectGraph(child));
                }
            }
        }
        None
    }
}
