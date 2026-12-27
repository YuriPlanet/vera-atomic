// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::ValueInput;

mod entities;
pub(super) mod primitives;

pub(crate) fn validate_placement_houses(
    rules: &Rules,
    house_count: u32,
    unsupported: &mut InitError,
) {
    for (index, profile) in rules.cell_placements.iter().enumerate() {
        if let engine_schema::PlacementHouse::Fixed(id) = profile.house
            && u32::from(id) >= house_count
        {
            unsupported.reject(
                RuntimeUnsupported::CellPlacement(engine_schema::CellPlacementId(index as u32)),
                None,
                RuntimeUnsupportedReason::Field("House (must refer to an available player slot)"),
            );
        }
    }
}

fn valid_ground_surfaces(surfaces: engine_schema::SurfaceMask) -> bool {
    surfaces.0 & 3 != 0 && surfaces.0 & !7 == 0
}

fn validate_pathfinding(profile: &engine_schema::PathfindingDef, unsupported: &mut InitError) {
    if let Some(field) = profile.invalid_runtime_field() {
        unsupported.reject(
            RuntimeUnsupported::Pathfinding,
            None,
            RuntimeUnsupportedReason::Field(field),
        );
    }
}

/// Capability checks belong to the executor, not the static compiler.
pub(crate) fn compute_unsupported(
    rules: &Rules,
    event_rules: &EventRules,
    has_map: bool,
) -> InitError {
    let mut unsupported = InitError::default();
    validate_pathfinding(&rules.pathfinding, &mut unsupported);
    for (kind, condition) in [
        (
            RuntimeUnsupported::FogOfWar,
            rules.fog_of_war().radar_condition,
        ),
        (
            RuntimeUnsupported::Diplomacy,
            rules.diplomacy.and_then(|policy| policy.change_condition),
        ),
    ] {
        let Some(condition) = condition else {
            continue;
        };
        let mut budget = crate::world::ui_view::MAX_UI_BUTTON_CONDITION_WORK;
        if conditions::supported_list_bounded(
            rules,
            &[Condition::Ref(condition)],
            &mut budget,
            &|op| Sim::ui_condition_supported(rules, op, false),
        )
        .is_err()
        {
            unsupported.reject(
                kind,
                None,
                RuntimeUnsupportedReason::Condition(Condition::Ref(condition)),
            );
        }
    }
    let mut effect_validation = effects::EventValidation::default();
    for (index, def) in rules.abilities.iter().enumerate() {
        if def.activation.subject != engine_schema::AbilitySubject::House {
            continue;
        }
        let id = engine_schema::AbilityId(index as u32);
        let reason = if let Err(field) = abilities::validate_active_ability(rules, id, has_map) {
            Some(RuntimeUnsupportedReason::Field(field))
        } else {
            super::cast::cast_effect_problem_for(
                rules,
                event_rules,
                None,
                id,
                &mut effect_validation,
                false,
            )
            .map(|(site, problem)| RuntimeUnsupportedReason::AbilityEffect(id, site, problem))
        };
        if let Some(reason) = reason {
            unsupported.reject(RuntimeUnsupported::Ability(id), None, reason);
        }
    }
    for (id, entity) in rules.templates().iter().enumerate() {
        let template = TemplateId(id as u32);
        if let Some(reason) = entities::problem(
            rules,
            event_rules,
            template,
            entity,
            has_map,
            &mut effect_validation,
        )
        .or_else(|| {
            (!visibility::supported(rules, entity, has_map)).then_some(
                RuntimeUnsupportedReason::Field(
                    "Visibility (requires a supported detector area on a map)",
                ),
            )
        }) {
            unsupported.reject(RuntimeUnsupported::Entity(template), None, reason);
        }
    }
    let scope_ok = |actor, counter| values::counter_supported(rules, actor, counter);
    for (id, resource) in rules.tile_resources.iter().enumerate() {
        if let Some(signal) = resource.pulse {
            let bucket = Bucket::Timer(TimerKind::Signal(signal));
            if rules.rules()[signal.0 as usize].event != EventKind::CustomSignal(signal)
                || (event_rules.global.get(bucket).is_empty()
                    && !event_rules
                        .templates
                        .iter()
                        .any(|buckets| !buckets.get(bucket).is_empty()))
            {
                unsupported.reject(
                    RuntimeUnsupported::TileResource(engine_schema::TileResourceId(id as u32)),
                    Some(signal),
                    RuntimeUnsupportedReason::Field(
                        "Pulse (requires a subscribed matching custom signal)",
                    ),
                );
            }
        }
    }
    let (reachable, dynamic) = reachable_statuses(rules);
    let status_events: Vec<EventId> = rules
        .statuses
        .iter()
        .enumerate()
        .filter(|(id, _)| reachable[*id])
        .flat_map(|(_, status)| [status.pulse, status.damage_response])
        .flatten()
        .collect();
    for (id, status) in rules.statuses.iter().enumerate() {
        if !reachable[id] {
            continue;
        }
        let valid_event = |event: EventId, pulse: bool| {
            rules.rules().get(event.0 as usize).is_some_and(|event| {
                !event.global
                    && event.templates.is_empty()
                    && if pulse {
                        matches!(event.event, EventKind::CustomSignal(_))
                    } else {
                        matches!(
                            event.event,
                            EventKind::PreArmorDamage
                                | EventKind::PreTakeDamage
                                | EventKind::PreFatalDamage
                        )
                    }
            })
        };
        let condition_ok = |id| {
            conditions::supported(rules, Condition::Ref(id), &|op| {
                conditions::actor_inputs_available(rules, op, &|actor| {
                    !matches!(
                        actor,
                        ActorSelector::PreviousOwner | ActorSelector::NewOwner
                    )
                }) && match op {
                    Condition::Always
                    | Condition::Chance { .. }
                    | Condition::FramePhase { .. }
                    | Condition::OwnerHasEntityWithTag(_) => true,
                    Condition::LinkedSurface(actor, _)
                    | Condition::InPassRange(actor, _)
                    | Condition::OnLand(actor, _)
                    | Condition::OnLayer(actor, _)
                    | Condition::ContentTag(actor, ..)
                    | Condition::HasContents(actor)
                    | Condition::HasAttachments(actor)
                    | Condition::TransformFits(actor, ..)
                    | Condition::NavigationIdle(actor)
                    | Condition::EntityAlive(actor) => actor == ActorSelector::Self_,
                    Condition::HasStatus(actor, status) => {
                        actor == ActorSelector::Self_
                            && rules.statuses.get(status.0 as usize).is_some()
                    }
                    Condition::HasTag { actor, .. } => {
                        primitives::tag_actor(actor)
                            && !matches!(actor, ActorSelector::Source | ActorSelector::Target)
                    }
                    Condition::CompareValue { left, right, .. } => {
                        status_value_supported(rules, left) && status_value_supported(rules, right)
                    }
                    _ => false,
                }
            })
        };
        let checks = [
            (
                status.override_locomotor.is_none_or(|id| {
                    rules.locomotors.get(id.0 as usize).is_some_and(|l| {
                        if movement::is_ground_mode(l.mode) {
                            has_map
                                && valid_speed(l.speed_per_tick)
                                && valid_ground_motion(l)
                                && l.speed_by_land.iter().all(|speed| *speed >= 0)
                                && valid_ground_surfaces(l.surfaces)
                        } else {
                            matches!(
                                l.mode,
                                Some(
                                    engine_schema::LocomotorMode::Ballistic
                                        | engine_schema::LocomotorMode::Flight
                                )
                            ) && (has_map
                                || l.mode == Some(engine_schema::LocomotorMode::Ballistic))
                                && vector_motion::valid_locomotor(l)
                                && l.vector_motion.as_ref().is_none_or(|v| {
                                    v.launch.hold.is_none() && v.launch.ascent.is_none()
                                })
                        }
                    })
                }),
                "OverrideLocomotor (unsupported or invalid movement parameters)",
            ),
            (
                status.modifiers.iter().all(|(_, factor)| *factor >= 0),
                "Modifiers (expected nonnegative factors)",
            ),
            (
                status.policy.visibility.is_none_or(|v| {
                    has_map && v.radius > 0 && (v.detector_tag.0 as usize) < rules.tag_count()
                }),
                "Visibility (requires a map, detector tag and positive radius)",
            ),
            (
                status.period.is_none_or(|period| period > 0)
                    && status.period.is_some() == status.pulse.is_some(),
                "Period (requires a positive period and Pulse together)",
            ),
            (
                status.pulse.is_none_or(|event| valid_event(event, true)),
                "Pulse (requires an unmounted custom-signal event)",
            ),
            (
                status
                    .damage_response
                    .is_none_or(|event| valid_event(event, false)),
                "DamageResponse (requires an unmounted synchronous damage event)",
            ),
        ];
        let field = checks
            .into_iter()
            .find_map(|(valid, field)| (!valid).then_some(field))
            .or_else(|| {
                status
                    .disable_validator
                    .filter(|&id| !condition_ok(id))
                    .map(|_| "DisableValidator")
            })
            .or_else(|| {
                status
                    .remove_validator
                    .filter(|&id| !condition_ok(id))
                    .map(|_| "RemoveValidator")
            });
        if let Some(field) = field {
            unsupported.reject(
                RuntimeUnsupported::Status(engine_schema::StatusId(id as u32)),
                None,
                RuntimeUnsupportedReason::Field(field),
            );
        }
    }
    for (id, e) in rules.rules().iter().enumerate() {
        let status_event = status_events.contains(&EventId(id as u32));
        if !e.global && e.templates.is_empty() && !status_event {
            continue;
        }
        let damage_event = matches!(
            e.event,
            EventKind::PreArmorDamage
                | EventKind::PreTakeDamage
                | EventKind::PreFatalDamage
                | EventKind::PostTakeDamage
                | EventKind::PostDealDamage
                | EventKind::Death
        );
        let pre_damage = matches!(
            e.event,
            EventKind::PreArmorDamage | EventKind::PreTakeDamage | EventKind::PreFatalDamage
        );
        let trigger_ok = matches!(
            e.event,
            EventKind::Spawn
                | EventKind::PostHeal
                | EventKind::OwnerChanged
                | EventKind::ProducedFromFactory
                | EventKind::EnterContainer
                | EventKind::ExitContainer
                | EventKind::Fire
                | EventKind::Sustain(_)
                | EventKind::OrderAccepted
                | EventKind::MotionTimeout
                | EventKind::StatusExpired(_)
                | EventKind::CounterChanged(_)
                | EventKind::HouseDefeated
                | EventKind::Watch(_)
                | EventKind::Receipt(..)
                | EventKind::HouseTagChanged(..)
                | EventKind::CustomSignal(_)
        ) || (has_map
            && matches!(
                e.event,
                EventKind::CellEntered
                    | EventKind::CellContact
                    | EventKind::Landed
                    | EventKind::LandingBlocked
                    | EventKind::Contact
            ))
            || matches!(e.event, EventKind::PeriodicTick(interval) if interval > 0)
            || damage_event
            || e.event == EventKind::ReachTarget;
        let condition = e.conditions.iter().copied().find(|&condition| {
            !primitives::condition_supported_with_target(
                rules,
                condition,
                damage_event,
                true,
                has_map
                    && matches!(
                        e.event,
                        EventKind::ReachTarget
                            | EventKind::Contact
                            | EventKind::MotionTimeout
                            | EventKind::Fire
                            | EventKind::OrderAccepted
                            | EventKind::LandingBlocked
                            | EventKind::CustomSignal(_)
                    ),
            ) || (e.event != EventKind::OwnerChanged
                && primitives::snapshot_condition(rules, condition))
        });
        let entity_subject = match e.event {
            EventKind::Spawn
            | EventKind::PostHeal
            | EventKind::OwnerChanged
            | EventKind::ProducedFromFactory
            | EventKind::EnterContainer
            | EventKind::ExitContainer
            | EventKind::CellEntered
            | EventKind::CellContact
            | EventKind::Fire
            | EventKind::Sustain(_)
            | EventKind::Landed
            | EventKind::LandingBlocked
            | EventKind::OrderAccepted
            | EventKind::MotionTimeout
            | EventKind::Contact
            | EventKind::StatusExpired(_) => true,
            EventKind::CounterChanged(id) => scope_ok(ActorSelector::Self_, id),
            EventKind::Watch(watch) => watch.scope == engine_schema::WatchScope::Entity,
            EventKind::CustomSignal(_) | EventKind::PeriodicTick(_) => !e.global || status_event,
            _ if damage_event || e.event == EventKind::ReachTarget => true,
            _ => false,
        };
        let timer_ok = |actor, signal, delay| {
            delay > 0
                && match actor {
                    ActorSelector::Global
                    | ActorSelector::OwnerHouse
                    | ActorSelector::CasterHouse => event_rules.accepts_signal(None, signal),
                    ActorSelector::Self_ if !entity_subject => false,
                    ActorSelector::Self_ if status_event => {
                        let event_id = EventId(id as u32);
                        let references = |status: &engine_schema::StatusDef| {
                            [status.pulse, status.damage_response].contains(&Some(event_id))
                        };
                        let dynamically_applied = rules
                            .statuses
                            .iter()
                            .enumerate()
                            .any(|(i, status)| dynamic[i] && references(status));
                        rules
                            .templates()
                            .iter()
                            .enumerate()
                            .all(|(index, template)| {
                                let can_mount = dynamically_applied
                                    || template.statuses.iter().any(|status| {
                                        rules
                                            .statuses
                                            .get(status.0 as usize)
                                            .is_some_and(references)
                                    });
                                !can_mount
                                    || event_rules
                                        .accepts_signal(Some(TemplateId(index as u32)), signal)
                            })
                    }
                    ActorSelector::Self_ if e.global => {
                        event_rules.templates.iter().any(|buckets| {
                            !buckets
                                .get(Bucket::Timer(TimerKind::Signal(signal)))
                                .is_empty()
                        })
                    }
                    ActorSelector::Self_ => e
                        .templates
                        .iter()
                        .all(|&id| event_rules.accepts_signal(Some(id), signal)),
                    _ => false,
                }
        };
        let supported_effect = |effect, deferred, in_area| {
            if e.event != EventKind::OwnerChanged && primitives::snapshot_effect(rules, effect) {
                return false;
            }
            if e.order.is_some()
                && (deferred
                    || !matches!(
                        effect,
                        Effect::AddCounter { .. }
                            | Effect::SetCounter(..)
                            | Effect::ResetCounter(..)
                            | Effect::SetDamage(_)
                            | Effect::PreventDeath
                            | Effect::SignalAfter(..)
                            | Effect::SignalAfterIf(..)
                            | Effect::ResetTimer(..)
                            | Effect::AddTimerDuration(..)
                            | Effect::SetTimerPaused(..)
                            | Effect::CancelTimer(..)
                    ))
            {
                return false;
            }
            match effect {
                Effect::SetDamage(value) => {
                    pre_damage && e.order.is_some() && values::value_supported(rules, value, true)
                }
                Effect::PreventDeath => !deferred && e.event == EventKind::PreFatalDamage,
                effect => primitives::effect_supported(
                    rules,
                    event_rules,
                    primitives::EffectContext {
                        has_map,
                        entity_subject,
                        target_point: entity_subject,
                        damage_values: damage_event && !deferred,
                        self_damage_source: entity_subject
                            || matches!(e.event, EventKind::CustomSignal(signal)
                                if has_map && (rules.cell_fields.iter().any(|def| def.pulse_signal == signal)
                                    || rules.tile_effects.iter().any(|def| def.signal == signal)
                                    || rules.tile_resources.iter().any(|def| def.pulse == Some(signal)))),
                        launch: false,
                        target_entity: true,
                        bound_target: false,
                        in_area,
                        owner_change: e.event == EventKind::OwnerChanged,
                    },
                    effect,
                    timer_ok,
                ),
            }
        };
        let reason = if !trigger_ok {
            Some(RuntimeUnsupportedReason::Trigger(e.event))
        } else if matches!(
            e.event,
            EventKind::HouseDefeated | EventKind::HouseTagChanged(..)
        ) && !e.global
        {
            Some(RuntimeUnsupportedReason::Field(
                "House events require Global=yes",
            ))
        } else if e.order.is_some() && !pre_damage {
            Some(RuntimeUnsupportedReason::Field(
                "Order outside synchronous damage",
            ))
        } else if e.event == EventKind::PostDealDamage && e.global {
            Some(RuntimeUnsupportedReason::Field(
                "Global on OnPostDealDamage",
            ))
        } else if let Some(condition) = condition {
            Some(RuntimeUnsupportedReason::Condition(condition))
        } else {
            effect_validation
                .event_problem(rules, &e.effects, &supported_effect)
                .map(|problem| {
                    typed_enqueue_reason(
                        rules,
                        has_map,
                        problem,
                        RuntimeUnsupportedReason::Effect(problem),
                    )
                })
        };
        if let Some(reason) = reason {
            if status_event {
                for (status_id, status) in rules.statuses.iter().enumerate() {
                    if reachable[status_id]
                        && [status.pulse, status.damage_response]
                            .contains(&Some(EventId(id as u32)))
                    {
                        unsupported.reject(
                            RuntimeUnsupported::Status(engine_schema::StatusId(status_id as u32)),
                            Some(EventId(id as u32)),
                            reason,
                        );
                    }
                }
            } else {
                unsupported.reject(RuntimeUnsupported::Event(EventId(id as u32)), None, reason);
            }
        }
    }
    unsupported
}

mod support;
use support::*;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod pathfinding_tests {
    use super::*;

    #[test]
    fn invalid_runtime_pathfinding_is_rejected_before_scene_construction() {
        for (orthogonal, diagonal, urgency) in [
            (0, 1, [0, 1, 2]),
            (10, 9, [0, 1, 2]),
            (10, 21, [0, 1, 2]),
            (10, 10, [0, 0, 2]),
        ] {
            let pathfinding = engine_schema::PathfindingDef {
                orthogonal_step_cost: orthogonal,
                diagonal_step_cost: diagonal,
                replan_urgency_steps: urgency,
                ..engine_schema::PathfindingDef::default()
            };
            let mut errors = InitError::default();
            validate_pathfinding(&pathfinding, &mut errors);
            assert_eq!(
                errors.unsupported_operations,
                [RuntimeUnsupported::Pathfinding]
            );
        }
    }
}
