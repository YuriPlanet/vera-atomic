// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::{EntityDef, LocomotorMode, TriggerMode};

pub(super) fn problem(
    rules: &Rules,
    event_rules: &EventRules,
    template: TemplateId,
    entity: &EntityDef,
    has_map: bool,
    effects: &mut effects::EventValidation,
) -> Option<RuntimeUnsupportedReason> {
    use RuntimeUnsupportedReason::{Ability, Field};

    if let Some(service) = &entity.surface_service {
        if !has_map {
            return Some(Field("surface Service requires a map"));
        }
        let condition = Condition::Ref(service.complete);
        if !primitives::condition_supported(rules, condition, false)
            || primitives::snapshot_condition(rules, condition)
        {
            return Some(Field(
                "Service.CompleteCondition requires a visiting entity context",
            ));
        }
    }
    if !has_map {
        let automatic_queue = entity.abilities.iter().copied().find(|id| {
            rules.abilities.get(id.0 as usize).is_some_and(|def| {
                def.queue_manager.is_some()
                    && def
                        .activation
                        .triggers
                        .is_some_and(TriggerMode::dependency_driven)
            })
        });
        let weapon = crate::weapons::weapon_abilities(rules, entity)
            .next()
            .map(|(id, _)| id);
        if let Some(ability) = automatic_queue.or(weapon) {
            return Some(Ability(ability, "automatic cast requires a map"));
        }
    }

    let locomotor = entity
        .locomotor
        .and_then(|id| rules.locomotors.get(id.0 as usize));
    let ballistic = locomotor.is_some_and(|l| l.mode == Some(LocomotorMode::Ballistic));
    let flight = locomotor.is_some_and(|l| l.mode == Some(LocomotorMode::Flight));
    if !(0..=(1024_i64 << 32)).contains(&entity.collision_height) {
        return Some(Field(
            "Collider.Height requires a bounded nonnegative height",
        ));
    }
    if locomotor
        .and_then(|l| l.vector_motion.as_ref())
        .is_some_and(|v| {
            v.blocked_by_tags
                .iter()
                .any(|tag| tag.0 as usize >= rules.tag_count())
        })
    {
        return Some(Field("BlockedByTags reference"));
    }
    if let Some(reason) = locomotor.and_then(|l| entity.controller_error(l)) {
        return Some(Field(reason));
    }
    if entity
        .placement
        .is_some_and(|(filter, _)| !crate::target_filter::supported(rules, filter))
    {
        return Some(Field("Placement.ProviderFilter"));
    }
    if let Some(field) = topology::template_unsupported_field(entity, has_map, ballistic) {
        return Some(Field(field));
    }
    if !has_map && let Some(&ability) = entity.abilities.first() {
        return Some(Ability(ability, "requires a map"));
    }
    if entity
        .counters
        .iter()
        .any(|id| rules.counters()[id.0 as usize].scope != Scope::Entity)
    {
        return Some(Field("Counters (entity mounts require Scope=Entity)"));
    }
    if (entity.max_hp.is_some() || entity.armor.is_some()) && entity.max_hp.is_none_or(|hp| hp <= 0)
    {
        return Some(Field("Vitality.MaxHP (requires a positive value)"));
    }
    if entity.locomotor.is_some() {
        match locomotor {
            None => return Some(Field("Locomotor reference")),
            Some(l) if movement::is_ground_mode(l.mode) && !has_map => {
                return Some(Field("Locomotor.Mode requires a map"));
            }
            Some(l) if movement::is_ground_mode(l.mode) && l.nav_clearance == 0 => {
                return Some(Field("Locomotor.NavClearance (requires at least 1)"));
            }
            Some(l) if movement::is_ground_mode(l.mode) && !super::valid_ground_motion(l) => {
                return Some(Field("Locomotor ground turning configuration"));
            }
            Some(l) if movement::is_ground_mode(l.mode) && !valid_speed(l.speed_per_tick) => {
                return Some(Field("Locomotor.SpeedPerTick for ground movement"));
            }
            Some(l)
                if movement::is_ground_mode(l.mode)
                    && !super::valid_ground_surfaces(l.surfaces) =>
            {
                return Some(Field("Locomotor.Surfaces for ground movement"));
            }
            Some(l)
                if ballistic
                    && (!projectile::valid_locomotor(l)
                        || !l.valid_launch_link(&rules.data_links)) =>
            {
                return Some(Field("Locomotor ballistic vector profile"));
            }
            Some(l)
                if (flight || ballistic)
                    && l.vector_motion.as_ref().is_some_and(|v| {
                        !has_map && (v.blocked_by_terrain || !v.blocked_by_tags.is_empty())
                    }) =>
            {
                return Some(Field("vector collision requires a map"));
            }
            Some(l) if flight && (!has_map || !air_flight::valid_controlled_profile(l)) => {
                return Some(Field("Flight requires a map and valid vector parameters"));
            }
            Some(l) if movement::is_ground_mode(l.mode) || ballistic || flight => {}
            Some(_) => return Some(Field("Locomotor.Mode is not executable")),
        }
    }
    for (ability, def) in crate::weapons::weapon_abilities(rules, entity) {
        use crate::abilities_domain::validation::ValidationContext;
        if let Err(field) = abilities::validate_weapon_cast_fields(rules, ability, has_map) {
            return Some(Ability(ability, field));
        }
        let result = if def.queue_manager.is_some() {
            production::validate_queue_fields_after_cast(rules, ability, ValidationContext::Weapon)
        } else {
            production::validate_ability_birth_for(rules, ability, ValidationContext::Weapon)
        };
        if let Err(field) = result {
            return Some(Ability(ability, field));
        }
        if let Some((site, problem)) = super::super::cast::weapon_cast_effect_problem(
            rules,
            event_rules,
            template,
            ability,
            effects,
        ) {
            return Some(super::typed_enqueue_reason(
                rules,
                has_map,
                problem,
                RuntimeUnsupportedReason::AbilityEffect(ability, site, problem),
            ));
        }
    }
    if !super::super::weapons::supported(rules, entity, has_map) {
        return Some(Field("Ability SearchArea, burst or filters"));
    }
    for &ability in &entity.abilities {
        let Some(def) = rules.abilities.get(ability.0 as usize) else {
            return Some(Ability(ability, "Abilities reference"));
        };
        if def.cooldown.key(ability).0 as usize >= rules.abilities.len() {
            return Some(Ability(ability, "CooldownKey reference"));
        }
        if def.search_area.is_none() && !def.select_conditions.is_empty() {
            let first_input = def.cast_steps.iter().find_map(|id| {
                rules
                    .cast_steps
                    .get(id.0 as usize)
                    .and_then(|step| step.input)
            });
            let Some(first_input) = first_input else {
                return Some(Ability(ability, "SelectCondition requires a target input"));
            };
            if !conditions::supported_list(rules, &def.select_conditions, &|condition| {
                target_filter::condition_supported(rules, condition)
                    && conditions::actor_inputs_available(rules, condition, &|actor| {
                        actor != ActorSelector::Target
                            || first_input == engine_schema::CastInput::Entity
                    })
            }) {
                return Some(Ability(ability, "SelectCondition for its first input"));
            }
        }
        if def.costs().iter().any(|cost| {
            rules
                .counters()
                .get(cost.counter.0 as usize)
                .is_some_and(|counter| counter.scope == Scope::Entity)
                && !entity.counters.contains(&cost.counter)
        }) {
            return Some(Ability(ability, "Cost Entity counter is not mounted"));
        }
        if let Some(problem) = super::super::eject::problem(rules, event_rules, ability, effects) {
            return Some(super::typed_enqueue_reason(
                rules,
                has_map,
                problem,
                RuntimeUnsupportedReason::AbilityEffect(
                    ability,
                    AbilityEffectSite::EjectEffect,
                    problem,
                ),
            ));
        }
        if def.search_area.is_some()
            && !def
                .activation
                .triggers
                .is_some_and(TriggerMode::allows_active)
        {
            continue;
        }
        if def.queue_manager.is_some() {
            if def.search_area.is_none()
                && def
                    .activation
                    .triggers
                    .is_some_and(TriggerMode::allows_auto)
                && let Err(field) = abilities::validate_automatic_cast_fields(
                    rules,
                    ability,
                    has_map,
                    crate::abilities_domain::validation::ValidationContext::QueueLane,
                )
            {
                return Some(Ability(ability, field));
            }
            if let Err(field) = production::validate_ability(rules, ability, has_map) {
                return Some(Ability(ability, field));
            }
        } else {
            if let Err(field) = abilities::validate_active_ability(rules, ability, has_map) {
                return Some(Ability(ability, field));
            }
            if let Err(field) = production::validate_ability_birth(rules, ability) {
                return Some(Ability(ability, field));
            }
        }
        if let Some((site, problem)) =
            super::super::cast::cast_effect_problem(rules, event_rules, template, ability, effects)
        {
            return Some(super::typed_enqueue_reason(
                rules,
                has_map,
                problem,
                RuntimeUnsupportedReason::AbilityEffect(ability, site, problem),
            ));
        }
    }
    None
}
