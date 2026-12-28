// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::abilities_domain::validation::ValidationContext;

/// Structural capability validation; the shared effect executor must also
/// validate every referenced effect and selector before simulation starts.
pub(crate) fn validate_active_ability(
    rules: &Rules,
    id: AbilityId,
    has_map: bool,
) -> Result<(), &'static str> {
    validate_cast_fields(rules, id, has_map, ValidationContext::Direct)?;
    if !rules.abilities[id.0 as usize]
        .activation
        .triggers
        .is_some_and(TriggerMode::allows_active)
    {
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
    context: ValidationContext,
) -> Result<(), &'static str> {
    validate_cast_fields_for(rules, id, has_map, context)
}

pub(crate) fn validate_weapon_cast_fields(
    rules: &Rules,
    id: AbilityId,
    has_map: bool,
) -> Result<(), &'static str> {
    validate_automatic_cast_fields(rules, id, has_map, ValidationContext::Weapon)?;
    validate_cast_fields_for(rules, id, has_map, ValidationContext::Weapon)
}

/// A ground trigger cannot supply an entity unless the stage searches for one.
pub(crate) fn weapon_cell_inputs_resolvable(rules: &Rules, id: AbilityId) -> bool {
    rules.abilities.get(id.0 as usize).is_some_and(|ability| {
        ability.cast_steps.iter().all(|&step| {
            rules.cast_steps.get(step.0 as usize).is_some_and(|step| {
                step.input != Some(CastInput::Entity) || step.auto_search_area.is_some()
            })
        })
    })
}

fn validate_cast_fields_for(
    rules: &Rules,
    id: AbilityId,
    has_map: bool,
    context: ValidationContext,
) -> Result<(), &'static str> {
    if !has_map {
        return Err("active ability without a map");
    }
    let ability = rules
        .abilities
        .get(id.0 as usize)
        .ok_or("Abilities reference")?;
    if let Some((field, _)) = ability.invalid_timing() {
        return Err(field);
    }
    let basic = [
        (
            conditions::ability_start_conditions_supported(rules, id),
            "StartCondition or its evaluation budget",
        ),
        (
            ability.cast_steps.len() <= u16::MAX as usize,
            "CastSteps count",
        ),
        (
            context.has_trigger_binding()
                || ability.search_area.is_some()
                || !ability.cast_steps.is_empty()
                || ability.target_filter.is_none(),
            "TargetFilter without CastSteps",
        ),
        (
            ability.valid_retained_birth(&rules.data_links)
                && ability.data_links.len() <= 16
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
    if !context.has_trigger_binding()
        && !conditions::supported_list(rules, &ability.start_conditions, &|condition| {
            admission_condition_available(rules, condition)
        })
    {
        return Err("StartCondition requires a target unavailable at admission");
    }
    if ability
        .activation
        .charge_condition
        .is_some_and(|condition| {
            !conditions::supported_list(rules, &[condition], &|op| {
                target_filter::condition_supported(rules, op)
                    && (context.has_trigger_binding() || admission_condition_available(rules, op))
            })
        })
    {
        return Err("ChargeCondition requires supported inputs available at admission");
    }
    if ability.abandon_when.is_some_and(|condition| {
        ability.queue_manager.is_none()
            || !conditions::supported_list(rules, &[condition], &|c| {
                admission_condition_available(rules, c)
            })
    }) {
        return Err("AbandonWhen requires QueueManager and a target available at admission");
    }
    if !ability.valid_cost_scale(&rules.value_exprs, rules.counters()) {
        return Err("CostScale");
    }
    if !ability.valid_payment(rules.counters()) {
        return Err("Cost (requires a positive House or Entity counter debit)");
    }
    if ability
        .target_filter
        .is_some_and(|id| !target_filter::supported(rules, id))
    {
        return Err("TargetFilter");
    }
    let mut previous = false;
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
        if let Some(status) = step.require_visible_status
            && (step.input != Some(CastInput::Entity)
                || rules.statuses.get(status.0 as usize).is_none())
        {
            return Err("CastStep.RequireVisibleStatus for its Input");
        }
        if step.requires_previous() && !previous {
            return Err("CastStep origin requires previous input");
        }
        previous |= step.input.is_some();
        if step.capture.area().is_some_and(|id| {
            step.input.is_none()
                || rules
                    .search_areas
                    .get(id.0 as usize)
                    .is_none_or(|&area| !area_effects::supported(rules, area))
        }) {
            return Err("CastStep.CaptureArea for its Input");
        }
        if step.auto_search_area.is_some_and(|id| {
            step.input.is_none()
                || rules
                    .search_areas
                    .get(id.0 as usize)
                    .is_none_or(|&area| !area_effects::supported(rules, area))
        }) {
            return Err("CastStep.AutoSearchArea for its Input");
        }
        if step.auto_search_origin.is_some() && step.auto_search_area.is_none() {
            return Err("CastStep.AutoSearchOrigin requires AutoSearchArea");
        }
    }
    if !context.has_trigger_binding()
        && ability.search_area.is_none()
        && ability.target_filter.is_some()
        && !ability
            .cast_steps
            .iter()
            .any(|id| rules.cast_steps[id.0 as usize].input == Some(CastInput::Entity))
    {
        return Err("TargetFilter without an Entity CastStep");
    }
    Ok(())
}

/// Automatic entries must be able to supply every declared stage input.
pub(crate) fn validate_automatic_cast_fields(
    rules: &Rules,
    id: AbilityId,
    has_map: bool,
    context: ValidationContext,
) -> Result<(), &'static str> {
    if !has_map {
        return Err("automatic cast requires a map");
    }
    let ability = rules
        .abilities
        .get(id.0 as usize)
        .ok_or("Abilities reference")?;
    let mut previous = false;
    for &step_id in &ability.cast_steps {
        let step = rules
            .cast_steps
            .get(step_id.0 as usize)
            .ok_or("CastSteps reference")?;
        if step.auto_search_origin.is_some() && step.auto_search_area.is_none() {
            return Err("CastStep.AutoSearchOrigin requires AutoSearchArea");
        }
        if step.auto_search_origin == Some(engine_schema::AutoSearchOrigin::Previous) && !previous {
            return Err("CastStep.AutoSearchOrigin requires previous input");
        }
        if let Some(area) = step.auto_search_area
            && (step.input.is_none()
                || rules
                    .search_areas
                    .get(area.0 as usize)
                    .is_none_or(|&area| !area_effects::supported(rules, area)))
        {
            return Err("CastStep.AutoSearchArea for its Input");
        }
        if step.input.is_some() && step.auto_search_area.is_none() && !context.has_trigger_binding()
        {
            return Err("CastStep.Input requires automatic target");
        }
        previous |= step.input.is_some();
    }
    Ok(())
}

pub(super) fn admission_condition_available(rules: &Rules, condition: Condition) -> bool {
    conditions::actor_inputs_available(rules, condition, &|actor| actor != ActorSelector::Target)
}
