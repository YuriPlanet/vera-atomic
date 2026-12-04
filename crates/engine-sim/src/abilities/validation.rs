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
    validate_cast_fields(rules, id, has_map)?;
    if rules.abilities[id.0 as usize].trigger_mode != Some(TriggerMode::Active) {
        return Err("TriggerMode (an active cast requires Active)");
    }
    Ok(())
}

/// Validate fields shared by queued and direct casts independently of the
/// trigger and queue execution policy.
pub(crate) fn validate_cast_fields(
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
            conditions::ability_start_conditions_supported(rules, id),
            "StartCondition or its evaluation budget",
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
            ability.data_links.len() <= 16
                && ability
                    .data_links
                    .iter()
                    .all(|&id| data_link::supported(rules, id)),
            "DataLink or its Condition/ApplyToChild",
        ),
    ];
    if let Some((_, field)) = basic.into_iter().find(|(supported, _)| !*supported) {
        return Err(field);
    }
    if !conditions::supported_list(rules, &ability.start_conditions, &|condition| {
        admission_condition_available(rules, condition)
    }) {
        return Err("StartCondition requires a target unavailable at admission");
    }
    if ability.cost.is_some_and(|cost| {
        cost.amount <= 0
            || rules
                .counters()
                .get(cost.counter.0 as usize)
                .is_none_or(|counter| !matches!(counter.scope, Scope::House | Scope::Entity))
    }) {
        return Err("Cost (requires a positive House or Entity counter debit)");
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
            || (step.input != Some(CastInput::Entity) && step.target_filter.is_some())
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
    if ability.target_filter.is_some()
        && !ability
            .cast_steps
            .iter()
            .any(|id| rules.cast_steps[id.0 as usize].input == Some(CastInput::Entity))
    {
        return Err("TargetFilter without an Entity CastStep");
    }
    Ok(())
}

fn admission_condition_available(rules: &Rules, condition: Condition) -> bool {
    conditions::actor_inputs_available(rules, condition, &|actor| actor != ActorSelector::Target)
}
