// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

// Both source and packed rules must satisfy the same cross-table constraints,
// including operations in an event that has no current subscribers.
impl TypedTables {
    pub(crate) fn invalid_effect_link(&self) -> Option<(&'static str, usize, &'static str)> {
        let operations = self
            .effects
            .iter()
            .enumerate()
            .flat_map(|(i, e)| e.op.iter().map(move |op| ("Effect", i, op)))
            .chain(
                self.events
                    .iter()
                    .enumerate()
                    .flat_map(|(i, e)| e.effects.iter().map(move |op| ("Event", i, op))),
            )
            .chain(
                self.abilities
                    .iter()
                    .enumerate()
                    .flat_map(|(i, e)| e.effects.iter().map(move |op| ("Ability", i, op))),
            )
            .chain(
                self.cast_steps
                    .iter()
                    .enumerate()
                    .flat_map(|(i, e)| e.effects.iter().map(move |op| ("CastStep", i, op))),
            );
        for (kind, index, op) in operations {
            let error = match *op {
                EffectOp::Relocate(_, _, RelocationMode::AvailableOnMismatch(id))
                    if id.0 as usize >= self.effects.len() =>
                {
                    "unknown relocation terrain mismatch effect"
                }
                EffectOp::Distribute(_, id, contact, _, _)
                    if self
                        .search_areas
                        .get(id.0 as usize)
                        .zip(self.search_areas.get(contact.0 as usize))
                        .is_none_or(|(area, fallback)| {
                            fallback.max_targets != 1
                                || area.surface_source != fallback.surface_source
                        }) =>
                {
                    "Eff_Distribute requires matching SurfaceSource and fallback MaxTargets=1"
                }
                EffectOp::TransferCounterScaled(_, src, to, dst, _, terms)
                    if !terms.valid(src, dst, &self.counters)
                        || terms.scale.is_some_and(|(id, _)| {
                            !to.accepts_scaled_credit() || id.0 as usize >= self.value_exprs.len()
                        }) =>
                {
                    "transfer requires a positive Limit, Share in (0,1] and for scaled transfers OwnerHouse or SourceHouse, a known Scale and a distinct House Remainder with range 0..4294967295 and initial zero"
                }
                EffectOp::SetModifier(_, _, _, ModifierFactor::Expr(id))
                    if id.0 as usize >= self.value_exprs.len() =>
                {
                    "unknown modifier expression"
                }
                _ => continue,
            };
            return Some((kind, index, error));
        }
        None
    }
}
