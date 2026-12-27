// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic, stateless weighted selection within the enclosing bucket.

use super::*;
use engine_schema::{EffectId, WeightedChoiceId};

impl Sim {
    pub(super) fn choose_weighted(
        &self,
        event: Event,
        id: WeightedChoiceId,
        origin: EffectOrigin,
        budget: &mut WriteBudget,
        mut push: impl FnMut(EffectId),
    ) -> BucketResult {
        let choice = &self.rules.weighted_choices[id.0 as usize];
        spend_effect_work(&mut budget.effects, choice.choices.len(), origin)?;
        let total = choice
            .choices
            .iter()
            .try_fold(0_u64, |sum, item| sum.checked_add(item.weight))
            .filter(|&sum| sum != 0)
            .ok_or((origin, DiagnosticKind::EffectWorkLimit))?;
        let sample = conditions::event_entropy(self.frame, event, choice.seed);
        let width = u64::from(choice.max_draws - choice.min_draws) + 1;
        let draws = choice.min_draws
            + if width == 1 {
                0
            } else {
                bounded(engine_math::mix_u64(!sample), width, origin, budget)? as u16
            };
        // Both expansion passes consume a LIFO stack. Preserve draw order,
        // including the single-draw stream of a composition inside an area.
        for ordinal in (0..draws).rev() {
            let seed = if ordinal == 0 {
                sample
            } else {
                engine_math::mix_u64(sample.wrapping_add(u64::from(ordinal)))
            };
            let mut draw = bounded(seed, total, origin, budget)?;
            for item in &choice.choices {
                spend_effect_work(&mut budget.effects, 1, origin)?;
                if draw < item.weight {
                    push(item.effect);
                    break;
                }
                draw -= item.weight;
            }
        }
        Ok(())
    }
}

// Reject the short prefix so each residue is represented equally.
// A failed bucket has no RNG state to roll back.
fn bounded(
    mut sample: u64,
    total: u64,
    origin: EffectOrigin,
    budget: &mut WriteBudget,
) -> BucketResult<u64> {
    let threshold = total.wrapping_neg() % total;
    for _ in 0..64 {
        spend_effect_work(&mut budget.effects, 1, origin)?;
        if sample >= threshold {
            return Ok(sample % total);
        }
        sample = engine_math::mix_u64(sample);
    }
    Err((origin, DiagnosticKind::EffectWorkLimit))
}
