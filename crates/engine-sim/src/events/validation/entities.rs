// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::{EntityDef, LocomotorMode};

pub(super) fn problem(
    rules: &Rules,
    event_rules: &EventRules,
    template: TemplateId,
    entity: &EntityDef,
    has_map: bool,
    effects: &mut effects::EventValidation,
) -> Option<RuntimeUnsupportedReason> {
    use RuntimeUnsupportedReason::{Ability, Field};

    let locomotor = entity
        .locomotor
        .and_then(|id| rules.locomotors.get(id.0 as usize));
    let ballistic = locomotor.is_some_and(|l| l.mode == Some(LocomotorMode::Ballistic));
    let flight = locomotor.is_some_and(|l| l.mode == Some(LocomotorMode::Flight));
    if !(0..=(1024_i64 << 32)).contains(&entity.collision_height)
        || (entity.collision_height > 0 && !entity.components.contains(&Component::Collider))
    {
        return Some(Field(
            "Collider.Height requires Collider and a bounded nonnegative height",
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
    if flight && (entity.blueprint == Some(true) || entity.footprint.len() > 1) {
        return Some(Field(
            "Flight does not support Blueprint or multi-cell Footprint",
        ));
    }
    if let Some(field) = topology::template_unsupported_field(entity, has_map, ballistic) {
        return Some(Field(field));
    }
    for &component in &entity.components {
        let supported = match component {
            Component::Transform
            | Component::Counters
            | Component::EcaHost
            | Component::Vitality
            | Component::UiBindings
            | Component::Weapons
            | Component::Appearance => true,
            Component::CommandQueue | Component::Abilities => has_map,
            Component::Collider => true,
        };
        if !supported {
            return Some(RuntimeUnsupportedReason::Component(component));
        }
    }
    if entity
        .counters
        .iter()
        .any(|id| rules.counters()[id.0 as usize].scope != Scope::Entity)
    {
        return Some(Field("Counters (entity mounts require Scope=Entity)"));
    }
    if entity.components.contains(&Component::Vitality) && entity.max_hp.is_none_or(|hp| hp <= 0) {
        return Some(Field("Vitality.MaxHP (requires a positive value)"));
    }
    if entity.locomotor.is_some() {
        match locomotor {
            None => return Some(Field("Locomotor reference")),
            Some(l) if !super::valid_contact(rules, l) => {
                return Some(Field("Locomotor contact configuration"));
            }
            Some(l) if movement::is_ground_mode(l.mode) && !has_map => {
                return Some(Field("Locomotor.Mode requires a map"));
            }
            Some(l) if movement::is_ground_mode(l.mode) && !super::valid_ground_motion(l) => {
                return Some(Field("Locomotor ground turning configuration"));
            }
            Some(l) if movement::is_ground_mode(l.mode) && !valid_speed(l.speed) => {
                return Some(Field("Locomotor.Speed for ground movement"));
            }
            Some(l)
                if movement::is_ground_mode(l.mode)
                    && !super::valid_ground_surfaces(l.surfaces) =>
            {
                return Some(Field("Locomotor.Surfaces for ground movement"));
            }
            Some(l) if ballistic && !projectile::valid_locomotor(l) => {
                return Some(Field("Locomotor.Trajectory or its ballistic parameters"));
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
    for ability in entity.weapon_slots.iter().filter_map(|id| {
        rules
            .weapon_slots
            .get(id.0 as usize)
            .and_then(|slot| slot.ability)
    }) {
        if rules
            .abilities
            .get(ability.0 as usize)
            .and_then(|def| def.cost)
            .is_some_and(|cost| {
                rules
                    .counters()
                    .get(cost.counter.0 as usize)
                    .is_some_and(|counter| counter.scope == Scope::Entity)
                    && !entity.counters.contains(&cost.counter)
            })
        {
            return Some(Ability(ability, "Cost Entity counter is not mounted"));
        }
    }
    if !super::super::weapons::supported(rules, event_rules, template, entity, has_map, effects) {
        return Some(Field(
            "Weapons.Slots or the mounted weapon's SearchArea, filters or Ability",
        ));
    }
    let mut manager = None;
    for &ability in &entity.abilities {
        let Some(def) = rules.abilities.get(ability.0 as usize) else {
            return Some(Ability(ability, "Abilities reference"));
        };
        if def.cost.is_some_and(|cost| {
            rules
                .counters()
                .get(cost.counter.0 as usize)
                .is_some_and(|counter| counter.scope == Scope::Entity)
                && !entity.counters.contains(&cost.counter)
        }) {
            return Some(Ability(ability, "Cost Entity counter is not mounted"));
        }
        if def.queue_manager.is_some() {
            if let Err(field) = production::validate_ability(rules, ability, has_map) {
                return Some(Ability(ability, field));
            }
            if let Some(problem) =
                super::super::eject::problem(rules, event_rules, ability, effects)
            {
                return Some(RuntimeUnsupportedReason::AbilityEffect(
                    ability,
                    AbilityEffectSite::EjectEffect,
                    problem,
                ));
            }
            if entity.locomotor.is_some()
                && locomotor.is_none_or(|l| !movement::is_ground_mode(l.mode))
            {
                return Some(Ability(
                    ability,
                    "factory Locomotor.Mode (requires ground movement)",
                ));
            }
            if manager.is_some() && manager != def.queue_manager {
                return Some(Ability(ability, "second QueueManager on one entity"));
            }
            manager = def.queue_manager;
        } else {
            if let Err(field) = abilities::validate_active_ability(rules, ability, has_map) {
                return Some(Ability(ability, field));
            }
            if let Err(field) = production::validate_ability_birth(rules, ability) {
                return Some(Ability(ability, field));
            }
            if let Some(problem) =
                super::super::eject::problem(rules, event_rules, ability, effects)
            {
                return Some(RuntimeUnsupportedReason::AbilityEffect(
                    ability,
                    AbilityEffectSite::EjectEffect,
                    problem,
                ));
            }
        }
        if let Some((site, problem)) =
            super::super::cast::cast_effect_problem(rules, event_rules, template, ability, effects)
        {
            return Some(RuntimeUnsupportedReason::AbilityEffect(
                ability, site, problem,
            ));
        }
    }
    None
}
