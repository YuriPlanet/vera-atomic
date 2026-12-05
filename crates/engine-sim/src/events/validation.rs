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
        if u32::from(profile.house) >= house_count {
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

/// Capability checks belong to the executor, not the static compiler.
pub(crate) fn compute_unsupported(
    rules: &Rules,
    event_rules: &EventRules,
    has_map: bool,
) -> InitError {
    let mut unsupported = InitError::default();
    let mut effect_validation = effects::EventValidation::default();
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
                    Condition::Always | Condition::Chance { .. } => true,
                    Condition::EntityAlive(actor) => actor == ActorSelector::Self_,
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
                        valid_contact(rules, l)
                            && if movement::is_ground_mode(l.mode) {
                                has_map
                                    && valid_speed(l.speed)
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
                                ) && vector_motion::valid_locomotor(l)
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
                | EventKind::OwnerChanged
                | EventKind::ProducedFromFactory
                | EventKind::EnterContainer
                | EventKind::ExitContainer
                | EventKind::Fire
                | EventKind::MotionTimeout
                | EventKind::StatusExpired(_)
                | EventKind::CounterChanged(_)
                | EventKind::HouseDefeated
                | EventKind::HouseTagLost(_)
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
            !primitives::condition_supported(rules, condition, damage_event)
                || (e.event != EventKind::OwnerChanged
                    && primitives::snapshot_condition(rules, condition))
        });
        let entity_subject = match e.event {
            EventKind::Spawn
            | EventKind::OwnerChanged
            | EventKind::ProducedFromFactory
            | EventKind::EnterContainer
            | EventKind::ExitContainer
            | EventKind::CellEntered
            | EventKind::CellContact
            | EventKind::Fire
            | EventKind::Landed
            | EventKind::LandingBlocked
            | EventKind::MotionTimeout
            | EventKind::Contact
            | EventKind::StatusExpired(_) => true,
            EventKind::CounterChanged(id) => scope_ok(ActorSelector::Self_, id),
            EventKind::CustomSignal(_) | EventKind::PeriodicTick(_) => !e.global || status_event,
            _ if damage_event || e.event == EventKind::ReachTarget => true,
            _ => false,
        };
        let timer_ok = |actor, signal, delay| {
            delay > 0
                && match actor {
                    ActorSelector::Global => event_rules.accepts_signal(None, signal),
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
        let supported_effect = |effect, deferred, _in_area| {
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
                        damage_values: damage_event && !deferred,
                        self_damage_source: entity_subject
                            || matches!(e.event, EventKind::CustomSignal(signal)
                                if has_map && (rules.tile_effects.iter().any(|def| def.signal == signal)
                                    || rules.tile_resources.iter().any(|def| def.pulse == Some(signal)))),
                        launch: false,
                        target_entity: true,
                        bound_target: false,
                        weapon_ground: false,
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
            EventKind::HouseDefeated | EventKind::HouseTagLost(_)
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

fn typed_enqueue_reason(
    rules: &Rules,
    has_map: bool,
    problem: RuntimeUnsupportedEffect,
    fallback: RuntimeUnsupportedReason,
) -> RuntimeUnsupportedReason {
    if let RuntimeUnsupportedEffect::Operation {
        operation: Effect::EnqueueAbility(_, ability),
        ..
    } = problem
        && let Err(field) =
            abilities::validate_automatic_cast_fields(rules, ability, has_map, false)
    {
        return RuntimeUnsupportedReason::Ability(ability, field);
    }
    fallback
}

// Follow only configurations reachable from entity mounts or attached rules.
fn reachable_statuses(rules: &Rules) -> (Vec<bool>, Vec<bool>) {
    enum Work {
        Status(engine_schema::StatusId),
        Event(EventId),
        Effect(Effect),
    }
    let mut seen_status = vec![false; rules.statuses.len()];
    let mut dynamic = vec![false; rules.statuses.len()];
    let mut seen_event = vec![false; rules.rules().len()];
    let mut seen_effect = vec![false; rules.effects.len()];
    let mut work = Vec::new();
    for entity in rules.templates() {
        work.extend(entity.statuses.iter().copied().map(Work::Status));
        for ability in entity
            .abilities
            .iter()
            .filter_map(|id| rules.abilities.get(id.0 as usize))
        {
            work.extend(
                ability
                    .effects
                    .iter()
                    .chain(&ability.eject_effect)
                    .copied()
                    .map(Work::Effect),
            );
            for step in ability
                .cast_steps
                .iter()
                .filter_map(|id| rules.cast_steps.get(id.0 as usize))
            {
                work.extend(step.effects.iter().copied().map(Work::Effect));
            }
        }
        for slot in &entity.weapon_slots {
            if let Some(ability) = rules
                .weapon_slots
                .get(slot.0 as usize)
                .and_then(|slot| slot.ability)
                .and_then(|id| rules.abilities.get(id.0 as usize))
            {
                work.extend(ability.effects.iter().copied().map(Work::Effect));
            }
        }
    }
    for (index, event) in rules.rules().iter().enumerate() {
        if event.global || !event.templates.is_empty() {
            work.push(Work::Event(EventId(index as u32)));
        }
    }
    while let Some(item) = work.pop() {
        match item {
            Work::Status(id) => {
                let index = id.0 as usize;
                let Some(seen) = seen_status.get_mut(index) else {
                    continue;
                };
                if *seen {
                    continue;
                }
                *seen = true;
                let status = &rules.statuses[index];
                work.extend(
                    [status.pulse, status.damage_response]
                        .into_iter()
                        .flatten()
                        .map(Work::Event),
                );
            }
            Work::Event(id) => {
                let index = id.0 as usize;
                let Some(seen) = seen_event.get_mut(index) else {
                    continue;
                };
                if *seen {
                    continue;
                }
                *seen = true;
                work.extend(
                    rules.rules()[index]
                        .effects
                        .iter()
                        .copied()
                        .map(Work::Effect),
                );
            }
            Work::Effect(Effect::ApplyStatus(_, id)) => {
                if let Some(applied) = dynamic.get_mut(id.0 as usize) {
                    *applied = true;
                }
                work.push(Work::Status(id));
            }
            Work::Effect(Effect::ChooseWeighted(id)) => {
                if let Some(choice) = rules.weighted_choices.get(id.0 as usize) {
                    work.extend(
                        choice
                            .choices
                            .iter()
                            .map(|branch| Work::Effect(Effect::Ref(branch.effect))),
                    );
                }
            }
            Work::Effect(
                Effect::SearchArea(_, _, id) | Effect::SearchCells(_, _, id) | Effect::Ref(id),
            ) => {
                let index = id.0 as usize;
                let Some(seen) = seen_effect.get_mut(index) else {
                    continue;
                };
                if *seen {
                    continue;
                }
                *seen = true;
                let def = &rules.effects[index];
                work.extend(def.op.map(Work::Effect));
                work.extend(
                    def.sequence
                        .iter()
                        .chain(&def.set)
                        .copied()
                        .map(|id| Work::Effect(Effect::Ref(id))),
                );
            }
            Work::Effect(_) => {}
        }
    }
    (seen_status, dynamic)
}

// Validators have a living entity and its owner, but no source, target or hit.
fn status_value_supported(rules: &Rules, input: ValueInput) -> bool {
    use engine_schema::ValueOp;
    let available = |actor| !matches!(actor, ActorSelector::Source | ActorSelector::Target);
    if !values::value_supported(rules, input, false) {
        return false;
    }
    let id = match input {
        ValueInput::Counter(actor, _) => return available(actor),
        ValueInput::Integer(_) => return true,
        ValueInput::Expr(id) => id,
    };
    rules.value_exprs[id.0 as usize]
        .ops
        .iter()
        .all(|op| match *op {
            ValueOp::Hp(actor) | ValueOp::MaxHp(actor) | ValueOp::Counter(actor, _) => {
                available(actor)
            }
            ValueOp::Distance(a, b) => available(a) && available(b),
            _ => true,
        })
}

fn valid_ground_motion(locomotor: &engine_schema::LocomotorDef) -> bool {
    locomotor.turn_rate <= 32768
        && locomotor.move_while_turning_angle <= 32768
        && (1..=(1_i64 << 32)).contains(&locomotor.corner_speed_factor)
        && locomotor.uphill_speed_factor > 0
        && locomotor.downhill_speed_factor > 0
        // Invalid or missing Speed is diagnosed separately by the caller.
        && locomotor.speed.is_none_or(|speed| {
            !valid_speed(Some(speed))
                || [locomotor.uphill_speed_factor, locomotor.downhill_speed_factor]
                    .into_iter()
                    .all(|factor| {
                        engine_schema::slope_speed_resolves(
                            speed,
                            &locomotor.speed_by_land,
                            locomotor.surfaces,
                            factor,
                        )
                    })
        })
}
fn valid_speed(speed: Option<i64>) -> bool {
    speed.is_some_and(|value| (1..=(1i64 << 32)).contains(&value))
}

fn valid_contact(rules: &Rules, locomotor: &engine_schema::LocomotorDef) -> bool {
    let has_tags = !locomotor.crush_tags.is_empty();
    (!has_tags && locomotor.crush_filter.is_none())
        || (has_tags
            && matches!(locomotor.mode, Some(engine_schema::LocomotorMode::Ground))
            && locomotor
                .crush_tags
                .iter()
                .all(|tag| (tag.0 as usize) < rules.tag_count())
            && locomotor
                .crush_filter
                .is_none_or(|id| target_filter::supported(rules, id)))
}

#[cfg(test)]
mod tests {
    use super::{valid_ground_motion, valid_ground_surfaces, valid_speed};

    #[test]
    fn ground_and_teleport_surfaces_require_ground_or_water() {
        use engine_schema::SurfaceMask;
        for mask in [0, 4, 8, 12] {
            assert!(!valid_ground_surfaces(SurfaceMask(mask)));
        }
        for mask in [1, 2, 3, 5, 6, 7] {
            assert!(valid_ground_surfaces(SurfaceMask(mask)));
        }
    }

    #[test]
    fn validates_stored_speed_boundaries() {
        for value in [
            None,
            Some(0),
            Some(-1),
            Some(i64::MIN),
            Some((1i64 << 32) + 1),
        ] {
            assert!(!valid_speed(value));
        }
        assert!(valid_speed(Some(1)));
        assert!(valid_speed(Some(1i64 << 32)));
    }

    #[test]
    fn typed_ground_slope_rejects_unrepresentable_speed_and_keeps_unit_default() {
        let mut locomotor = engine_schema::LocomotorDef {
            speed: Some(1_i64 << 31),
            uphill_speed_factor: 1,
            ..Default::default()
        };
        assert!(!valid_ground_motion(&locomotor));
        locomotor.uphill_speed_factor = 1_i64 << 32;
        locomotor.downhill_speed_factor = 1;
        assert!(!valid_ground_motion(&locomotor));
        locomotor.downhill_speed_factor = 1_i64 << 32;
        locomotor.speed = Some(1);
        locomotor.speed_by_land.fill(1);
        assert!(valid_ground_motion(&locomotor));
        locomotor.speed = None;
        assert!(valid_ground_motion(&locomotor));
        assert!(!valid_speed(locomotor.speed));
    }
}
