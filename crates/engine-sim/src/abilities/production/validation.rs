// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::abilities_domain::validation::ValidationContext;

pub(crate) fn ability_supported(rules: &Rules, ability: AbilityId, has_map: bool) -> bool {
    validate_ability(rules, ability, has_map).is_ok()
}

pub(crate) fn validate_ability(
    rules: &Rules,
    ability: AbilityId,
    has_map: bool,
) -> Result<(), &'static str> {
    if !has_map {
        return Err("QueueManager without a map");
    }
    rules
        .abilities
        .get(ability.0 as usize)
        .ok_or("Abilities reference")?;
    abilities::validate_cast_fields(rules, ability, has_map, ValidationContext::QueueLane)?;
    validate_queue_fields_after_cast(rules, ability, ValidationContext::QueueLane)
}

/// Queue-specific checks; callers must first validate the same cast and trigger binding.
pub(crate) fn validate_queue_fields_after_cast(
    rules: &Rules,
    ability: AbilityId,
    context: ValidationContext,
) -> Result<(), &'static str> {
    let def = rules
        .abilities
        .get(ability.0 as usize)
        .ok_or("Abilities reference")?;
    validate_ability_birth_for(rules, ability, context)?;
    let manager = def
        .queue_manager
        .and_then(|id| rules.queue_managers.get(id.0 as usize))
        .ok_or("QueueManager reference")?;
    let child = match def.produce_entity {
        Some(id) => Some(
            rules
                .templates()
                .get(id.0 as usize)
                .ok_or("ProduceEntity reference")?,
        ),
        None => None,
    };
    let concurrency_ok = match manager.mode {
        Some(QueueMode::SingleThread) => manager.concurrency.is_none_or(|n| n == 1),
        Some(QueueMode::MultiThreadParallel) => manager.concurrency.is_some_and(|n| n > 0),
        None => return Err("QueueManager.Mode"),
    };
    let basic = [
        (concurrency_ok, "QueueManager.Concurrency for its Mode"),
        (
            manager
                .scope
                .is_none_or(|s| matches!(s, Scope::Entity | Scope::House)),
            "QueueManager.Scope",
        ),
        (
            manager.capacity.is_none_or(|n| (1..=256).contains(&n)),
            "QueueManager.Capacity",
        ),
        (
            if child.is_some() && !context.has_trigger_binding() {
                (1..=256).contains(&manager.exit_offsets.len())
            } else {
                manager.exit_offsets.len() <= 256
            },
            "QueueManager.ExitOffsets",
        ),
    ];
    if let Some((_, field)) = basic.into_iter().find(|(supported, _)| !*supported) {
        return Err(field);
    }
    let conditions_ok = if !context.has_trigger_binding()
        && def.trigger_mode.is_some_and(TriggerMode::allows_auto)
    {
        auto_production::start_conditions_supported(rules, ability)
    } else {
        conditions::supported_list(rules, &def.start_conditions, &|condition| {
            target_filter::condition_supported(rules, condition)
        })
    };
    if !conditions_ok {
        return Err("StartCondition or its evaluation budget");
    }
    Ok(())
}

/// Birth checks require the same ability to have passed cast validation first.
pub(crate) fn validate_ability_birth(
    rules: &Rules,
    ability: AbilityId,
) -> Result<(), &'static str> {
    validate_ability_birth_for(rules, ability, ValidationContext::Direct)
}

/// Birth checks require the same ability to have passed cast validation first.
pub(crate) fn validate_ability_birth_for(
    rules: &Rules,
    ability: AbilityId,
    context: ValidationContext,
) -> Result<(), &'static str> {
    let def = rules
        .abilities
        .get(ability.0 as usize)
        .ok_or("Abilities reference")?;
    let Some(template) = def.produce_entity else {
        return if !def.eject_effect.is_empty() || !def.data_links.is_empty() {
            Err("EjectEffect or DataLink without ProduceEntity")
        } else {
            Ok(())
        };
    };
    let child = rules
        .templates()
        .get(template.0 as usize)
        .ok_or("ProduceEntity reference")?;
    if child.locomotor.is_some_and(|id| {
        rules.locomotors.get(id.0 as usize).is_none_or(|locomotor| {
            !crate::movement::is_ground_mode(locomotor.mode)
                && locomotor.mode != Some(engine_schema::LocomotorMode::Flight)
                && locomotor.mode != Some(engine_schema::LocomotorMode::Ballistic)
        })
    }) {
        return Err(
            "ProduceEntity.Locomotor (production supports ground, teleport, flight and ballistic children)",
        );
    }
    if def.queue_manager.is_none()
        && !context.has_trigger_binding()
        && def
            .cast_steps
            .last()
            .and_then(|id| rules.cast_steps.get(id.0 as usize))
            .is_none_or(|step| step.input.is_none())
    {
        return Err("ProduceEntity requires a target in its final CastStep");
    }
    Ok(())
}
