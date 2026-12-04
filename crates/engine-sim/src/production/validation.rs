// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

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
    abilities::validate_cast_fields(rules, ability, has_map)?;
    validate_queue_fields_after_cast(rules, ability, false)
}

/// Queue-specific checks after the caller has validated its trigger binding.
pub(crate) fn validate_queue_fields_after_cast(
    rules: &Rules,
    ability: AbilityId,
    weapon: bool,
) -> Result<(), &'static str> {
    let def = rules
        .abilities
        .get(ability.0 as usize)
        .ok_or("Abilities reference")?;
    validate_ability_birth_for(rules, ability, weapon)?;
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
            if child.is_some() && !weapon {
                (1..=256).contains(&manager.exit_offsets.len())
            } else {
                manager.exit_offsets.len() <= 256
            },
            "QueueManager.ExitOffsets",
        ),
        (def.charge_time.is_none_or(|n| n >= 0), "ChargeTime"),
        (def.cooldown.is_none_or(|n| n >= 0), "Cooldown"),
    ];
    if let Some((_, field)) = basic.into_iter().find(|(supported, _)| !*supported) {
        return Err(field);
    }
    if def.cost.is_some_and(|cost| {
        cost.amount <= 0
            || rules
                .counters()
                .get(cost.counter.0 as usize)
                .is_none_or(|counter| !matches!(counter.scope, Scope::House | Scope::Entity))
    }) {
        return Err("Cost (paid production requires a positive House or Entity counter debit)");
    }
    let conditions_ok = if !weapon && def.trigger_mode.is_some_and(TriggerMode::allows_auto) {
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

pub(crate) fn validate_ability_birth(
    rules: &Rules,
    ability: AbilityId,
) -> Result<(), &'static str> {
    validate_ability_birth_for(rules, ability, false)
}

pub(crate) fn validate_ability_birth_for(
    rules: &Rules,
    ability: AbilityId,
    trigger_binding: bool,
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
            "ProduceEntity.Locomotor (production supports ground, flight and ballistic children)",
        );
    }
    if def.queue_manager.is_none()
        && !trigger_binding
        && def
            .cast_steps
            .last()
            .and_then(|id| rules.cast_steps.get(id.0 as usize))
            .is_none_or(|step| step.input.is_none())
    {
        return Err("ProduceEntity requires a target in its final CastStep");
    }
    if def.data_links.len() > 16
        || def
            .data_links
            .iter()
            .any(|&id| !data_link::supported(rules, id))
    {
        return Err("DataLink or its Condition/ApplyToChild");
    }
    Ok(())
}
