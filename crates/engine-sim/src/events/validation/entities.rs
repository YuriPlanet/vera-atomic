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
            Component::Collider => ballistic,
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
            Some(l) if movement::is_ground_mode(l.mode) && !has_map => {
                return Some(Field("Locomotor.Mode requires a map"));
            }
            Some(l) if movement::is_ground_mode(l.mode) && !valid_speed(l.speed) => {
                return Some(Field("Locomotor.Speed for ground movement"));
            }
            Some(l) if ballistic && !projectile::valid_locomotor(l) => {
                return Some(Field("Locomotor.Trajectory or its ballistic parameters"));
            }
            Some(l) if movement::is_ground_mode(l.mode) || ballistic => {}
            Some(_) => return Some(Field("Locomotor.Mode is not executable")),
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
        if def.queue_manager.is_some() || def.produce_entity.is_some() {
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
            if let Some((site, problem)) = super::super::cast::cast_effect_problem(
                rules,
                event_rules,
                template,
                ability,
                effects,
            ) {
                return Some(RuntimeUnsupportedReason::AbilityEffect(
                    ability, site, problem,
                ));
            }
        }
    }
    None
}
