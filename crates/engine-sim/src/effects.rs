// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded resolution of named leaf effects. Sequence is not executed here.
use super::{Effect, Rules};

/// Limit the length of a single named reference path independently of frame work.
pub(super) const MAX_REFERENCE_NODES: usize = 4096;

pub(super) fn resolve_leaf(
    rules: &Rules,
    mut effect: Effect,
    budget: &mut usize,
) -> Result<Effect, ()> {
    let mut visited = 0;
    while let Effect::Ref(id) = effect {
        visited += 1;
        if visited > MAX_REFERENCE_NODES {
            return Err(());
        }
        *budget = budget.checked_sub(1).ok_or(())?;
        let def = rules.effects.get(id.0 as usize).ok_or(())?;
        // Sequence has a distinct serial-commit contract and remains unsupported.
        if !def.sequence.is_empty() {
            return Err(());
        }
        effect = def.op.ok_or(())?;
    }
    Ok(effect)
}
