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
    ) -> BucketResult<EffectId> {
        let choice = &self.rules.weighted_choices[id.0 as usize];
        spend_effect_work(&mut budget.effects, choice.choices.len(), origin)?;
        let total = choice
            .choices
            .iter()
            .try_fold(0_u64, |sum, item| sum.checked_add(item.weight))
            .filter(|&sum| sum != 0)
            .ok_or((origin, DiagnosticKind::EffectWorkLimit))?;
        // Reject the short prefix so each residue is represented equally.
        // There is no mutable RNG state to advance if the bucket is rejected.
        let threshold = total.wrapping_neg() % total;
        let mut sample = conditions::event_entropy(self.frame, event, choice.seed);
        for _ in 0..64 {
            spend_effect_work(&mut budget.effects, 1, origin)?;
            if sample >= threshold {
                let mut draw = sample % total;
                for item in &choice.choices {
                    spend_effect_work(&mut budget.effects, 1, origin)?;
                    if draw < item.weight {
                        return Ok(item.effect);
                    }
                    draw -= item.weight;
                }
                unreachable!("validated weighted choice")
            }
            sample = engine_math::mix_u64(sample);
        }
        Err((origin, DiagnosticKind::EffectWorkLimit))
    }
}
