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
    if let Some(s) = manager.service.filter(|_| def.produce_entity.is_some()) {
        let product = def
            .produce_entity
            .and_then(|t| rules.templates().get(t.0 as usize))
            .ok_or("Service product")?;
        if !product.events.contains(&s.pulse)
            || !rules
                .rules()
                .get(s.pulse.0 as usize)
                .is_some_and(|event| event.event == crate::EventKind::CustomSignal(s.pulse))
            || !manager.valid_service()
            || s.target_filter
                .is_some_and(|id| !target_filter::supported(rules, id))
            || !def.uses_exits()
            || !product.tags.contains(&s.client_tag)
            || !product.counters.contains(&s.resource)
            || !product
                .locomotor
                .and_then(|id| rules.locomotors.get(id.0 as usize))
                .is_some_and(|loco| {
                    crate::air_flight::valid_controlled_profile(loco)
                        && loco.vector_motion.as_ref().is_some_and(|motion| {
                            !motion.lands_when_idle()
                                && motion.lift_rate > 0
                                && motion.preferred_height > s.offset.2
                        })
                })
            || rules
                .counters()
                .get(s.resource.0 as usize)
                .is_none_or(|c| c.scope != Scope::Entity || c.min >= c.max)
        {
            return Err(
                "Service requires controlled flight, matching client tag and entity resource",
            );
        }
    }
    let basic = [
        (
            (1..=manager.capacity).contains(&manager.concurrency),
            "QueueManager.Concurrency",
        ),
        (
            matches!(manager.scope, Scope::Entity | Scope::House),
            "QueueManager.Scope",
        ),
        (manager.capacity <= 256, "QueueManager.Capacity"),
        (
            manager.exit_offsets.len() <= 256,
            "QueueManager.ExitOffsets",
        ),
    ];
    if let Some((_, field)) = basic.into_iter().find(|(supported, _)| !*supported) {
        return Err(field);
    }
    let conditions_ok = if !context.has_trigger_binding()
        && def
            .activation
            .triggers
            .is_some_and(TriggerMode::dependency_driven)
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
    if !def.valid_placement(&rules.queue_managers)
        || !def.valid_track_product(rules.templates(), &rules.locomotors)
    {
        return Err(if def.exit_track().is_some() {
            "invalid ProductPlacement=Track path, queue or mobile product"
        } else {
            "ProductPlacement=Exit requires a product and queue exits"
        });
    }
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
    if !def.uses_exits()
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
