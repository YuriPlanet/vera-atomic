// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Structural capability validation; the shared effect executor must also
/// validate every referenced effect and selector before simulation starts.
pub(crate) fn active_ability_supported(rules: &Rules, id: AbilityId, has_map: bool) -> bool {
    let Some(ability) = rules.abilities.get(id.0 as usize) else {
        return false;
    };
    has_map
        && ability.trigger_mode == Some(TriggerMode::Active)
        && ability.start_conditions.is_empty()
        && ability.queue_manager.is_none()
        && ability.produce_entity.is_none()
        && ability.charge_time.is_none_or(|n| n >= 0)
        && ability.cooldown.is_none_or(|n| n >= 0)
        && ability.cast_steps.len() <= u16::MAX as usize
        && (!ability.cast_steps.is_empty() || ability.target_filter.is_none())
        && ability.auto_charge.is_none()
        && ability.on_cancel_effect.is_empty()
        && ability.eject_effect.is_empty()
        && ability.data_link.is_none()
        && ability.cost.is_none_or(|cost| {
            cost.amount > 0
                && rules
                    .counters()
                    .get(cost.counter.0 as usize)
                    .is_some_and(|counter| counter.scope == Scope::House)
        })
        && ability
            .target_filter
            .is_none_or(|id| target_filter::supported(rules, id))
        && ability.cast_steps.iter().all(|id| {
            rules.cast_steps.get(id.0 as usize).is_some_and(|step| {
                step.range.is_none()
                    && step.inhibitor_filter.is_none()
                    && step.guide_filter.is_none()
                    && step
                        .target_filter
                        .is_none_or(|id| target_filter::supported(rules, id))
                    && (step.input == Some(CastInput::Entity)
                        || (step.target_filter.is_none() && ability.target_filter.is_none()))
                    && step.capture_area.is_none_or(|id| {
                        step.input.is_some()
                            && rules
                                .search_areas
                                .get(id.0 as usize)
                                .is_some_and(|&area| area_effects::supported(rules, area))
                    })
            })
        })
}
