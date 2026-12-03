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
    let def = rules
        .abilities
        .get(ability.0 as usize)
        .ok_or("Abilities reference")?;
    let manager = def
        .queue_manager
        .and_then(|id| rules.queue_managers.get(id.0 as usize))
        .ok_or("QueueManager reference")?;
    let child = def
        .produce_entity
        .and_then(|id| rules.templates().get(id.0 as usize))
        .ok_or("ProduceEntity reference")?;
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
            manager.capacity.is_none_or(|n| n > 0),
            "QueueManager.Capacity",
        ),
        (
            (1..=256).contains(&manager.exit_offsets.len()),
            "QueueManager.ExitOffsets",
        ),
        (
            def.charge_time.is_some_and(|n| n > 0),
            "ChargeTime (production requires a positive duration)",
        ),
        (
            matches!(
                def.trigger_mode,
                Some(TriggerMode::Active | TriggerMode::Auto)
            ),
            "TriggerMode (production accepts Active or Auto)",
        ),
        (
            def.cost_mode
                .is_none_or(|mode| matches!(mode, CostMode::Prepay | CostMode::DuringCharge)),
            "CostMode (production accepts Prepay or DuringCharge)",
        ),
        (def.target_filter.is_none(), "TargetFilter on production"),
        (def.cooldown.is_none(), "Cooldown on production"),
        (def.effects.is_empty(), "Effects on production"),
        (def.cast_steps.is_empty(), "CastSteps on production"),
    ];
    if let Some((_, field)) = basic.into_iter().find(|(supported, _)| !*supported) {
        return Err(field);
    }
    if def.trigger_mode == Some(TriggerMode::Auto) && def.cost.is_none()
        || def.cost.is_some_and(|cost| {
            cost.amount <= 0
                || !matches!(
                    def.cost_mode,
                    Some(CostMode::Prepay | CostMode::DuringCharge)
                )
                || rules
                    .counters()
                    .get(cost.counter.0 as usize)
                    .is_none_or(|counter| counter.scope != Scope::House)
        })
    {
        return Err("Cost (paid production requires a positive House counter debit)");
    }
    let conditions_ok = if def.trigger_mode == Some(TriggerMode::Auto) {
        auto_production::start_conditions_supported(rules, ability)
    } else {
        conditions::supported_list(rules, &def.start_conditions, &|condition| {
            target_filter::condition_supported(rules, condition)
        })
    };
    if !conditions_ok {
        return Err("StartCondition or its evaluation budget");
    }
    if child.locomotor.is_some_and(|id| {
        rules.locomotors.get(id.0 as usize).is_none_or(|locomotor| {
            !crate::movement::is_ground_mode(locomotor.mode)
                && locomotor.mode != Some(engine_schema::LocomotorMode::Flight)
        })
    }) {
        return Err("ProduceEntity.Locomotor (production supports ground and flight children)");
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
