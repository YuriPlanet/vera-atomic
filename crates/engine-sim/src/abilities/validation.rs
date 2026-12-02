// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Structural capability validation; the shared effect executor must also
/// validate every referenced effect and selector before simulation starts.
pub(crate) fn validate_active_ability(
    rules: &Rules,
    id: AbilityId,
    has_map: bool,
) -> Result<(), &'static str> {
    if !has_map {
        return Err("active ability without a map");
    }
    let ability = rules
        .abilities
        .get(id.0 as usize)
        .ok_or("Abilities reference")?;
    let basic = [
        (
            ability.trigger_mode == Some(TriggerMode::Active),
            "TriggerMode (an active cast requires Active)",
        ),
        (
            ability.start_conditions.is_empty(),
            "StartCondition on an active cast",
        ),
        (
            ability.queue_manager.is_none(),
            "QueueManager on an active cast",
        ),
        (
            ability.produce_entity.is_none(),
            "ProduceEntity on an active cast",
        ),
        (ability.charge_time.is_none_or(|n| n >= 0), "ChargeTime"),
        (ability.cooldown.is_none_or(|n| n >= 0), "Cooldown"),
        (
            ability.cast_steps.len() <= u16::MAX as usize,
            "CastSteps count",
        ),
        (
            !ability.cast_steps.is_empty() || ability.target_filter.is_none(),
            "TargetFilter without CastSteps",
        ),
        (
            ability.eject_effect.is_empty(),
            "EjectEffect on an active cast",
        ),
        (ability.data_links.is_empty(), "DataLink on an active cast"),
    ];
    if let Some((_, field)) = basic.into_iter().find(|(supported, _)| !*supported) {
        return Err(field);
    }
    if ability.cost.is_some_and(|cost| {
        cost.amount <= 0
            || rules
                .counters()
                .get(cost.counter.0 as usize)
                .is_none_or(|counter| counter.scope != Scope::House)
    }) {
        return Err("Cost (an active cast requires a positive House counter debit)");
    }
    if ability
        .target_filter
        .is_some_and(|id| !target_filter::supported(rules, id))
    {
        return Err("TargetFilter");
    }
    for id in &ability.cast_steps {
        let step = rules
            .cast_steps
            .get(id.0 as usize)
            .ok_or("CastSteps reference")?;
        if step
            .target_filter
            .is_some_and(|id| !target_filter::supported(rules, id))
            || (step.input != Some(CastInput::Entity)
                && (step.target_filter.is_some() || ability.target_filter.is_some()))
        {
            return Err("CastStep.TargetFilter for its Input");
        }
        if step.capture_area.is_some_and(|id| {
            step.input.is_none()
                || rules
                    .search_areas
                    .get(id.0 as usize)
                    .is_none_or(|&area| !area_effects::supported(rules, area))
        }) {
            return Err("CastStep.CaptureArea for its Input");
        }
    }
    Ok(())
}
