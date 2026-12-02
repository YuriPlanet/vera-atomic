// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::ValueInput;

pub(super) mod primitives;
pub(crate) use primitives::ability_effects_supported;

/// Capability checks belong to the executor, not the static compiler.
pub(crate) fn compute_unsupported(
    rules: &Rules,
    event_rules: &EventRules,
    has_map: bool,
) -> Vec<RuntimeUnsupported> {
    let mut unsupported = Vec::new();
    let mut effect_validation = effects::EventValidation::default();
    for (id, e) in rules.templates().iter().enumerate() {
        let ballistic = e
            .locomotor
            .and_then(|id| rules.locomotors.get(id.0 as usize))
            .is_some_and(|l| l.mode == Some(engine_schema::LocomotorMode::Ballistic));
        if !topology::template_supported(e, has_map, ballistic)
            || e.components.iter().any(|c| {
                !matches!(
                    c,
                    Component::Transform
                        | Component::Counters
                        | Component::EcaHost
                        | Component::Vitality
                        | Component::UiBindings
                        | Component::Weapons
                        | Component::Appearance
                ) && !(has_map && matches!(c, Component::CommandQueue | Component::Abilities))
                    && !(*c == Component::Collider
                        && (ballistic
                            || (e.blueprint == Some(true) && e.collider_enabled == Some(false))))
            })
            || e.counters
                .iter()
                .any(|counter| rules.counters()[counter.0 as usize].scope != Scope::Entity)
            || (e.components.contains(&Component::Vitality) && e.max_hp.is_none_or(|hp| hp <= 0))
            || e.locomotor.is_some_and(|id| {
                rules
                    .locomotors
                    .get(id.0 as usize)
                    .is_none_or(|locomotor| match locomotor.mode {
                        Some(engine_schema::LocomotorMode::GroundTrack) => {
                            !has_map || !valid_speed(locomotor.speed)
                        }
                        Some(engine_schema::LocomotorMode::Ballistic) => {
                            !projectile::valid_locomotor(locomotor)
                        }
                        _ => true,
                    })
            })
            || !super::weapons::supported(
                rules,
                event_rules,
                TemplateId(id as u32),
                e,
                has_map,
                &mut effect_validation,
            )
            || e.abilities.iter().any(|&ability| {
                if rules
                    .abilities
                    .get(ability.0 as usize)
                    .is_some_and(|def| def.queue_manager.is_some() || def.produce_entity.is_some())
                {
                    !production::ability_supported(rules, ability, has_map)
                        || e.locomotor.is_some_and(|id| {
                            rules.locomotors.get(id.0 as usize).is_none_or(|l| {
                                l.mode != Some(engine_schema::LocomotorMode::GroundTrack)
                            })
                        })
                } else {
                    !abilities::active_ability_supported(rules, ability, has_map)
                        || !super::cast::cast_effects_supported(
                            rules,
                            event_rules,
                            TemplateId(id as u32),
                            ability,
                            &mut effect_validation,
                        )
                }
            })
            || {
                let mut managers = e.abilities.iter().filter_map(|id| {
                    rules
                        .abilities
                        .get(id.0 as usize)
                        .and_then(|def| def.queue_manager)
                });
                managers
                    .next()
                    .is_some_and(|first| managers.any(|manager| manager != first))
            }
            || e.alpha.is_some_and(|alpha| {
                e.blueprint != Some(true) || !(0..=(1_i64 << 32)).contains(&alpha)
            })
            || e.collider_enabled
                .is_some_and(|enabled| e.blueprint != Some(true) || enabled)
        {
            unsupported.push(RuntimeUnsupported::Entity(TemplateId(id as u32)));
        }
    }
    let scope_ok = |actor, counter| values::counter_supported(rules, actor, counter);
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
            conditions::supported(rules, Condition::Ref(id), &|op| match op {
                Condition::Always => true,
                Condition::EntityAlive(actor) => actor == ActorSelector::Self_,
                Condition::HasTag { actor, .. } => {
                    primitives::tag_actor(actor)
                        && !matches!(actor, ActorSelector::Source | ActorSelector::Target)
                }
                Condition::CompareValue { left, right, .. } => {
                    status_value_supported(rules, left) && status_value_supported(rules, right)
                }
                _ => false,
            })
        };
        if status.modifiers.iter().any(|(_, factor)| *factor < 0)
            || status.period.is_some_and(|period| period == 0)
            || status.period.is_some() != status.pulse.is_some()
            || status.pulse.is_some_and(|event| !valid_event(event, true))
            || status
                .damage_response
                .is_some_and(|event| !valid_event(event, false))
            || status.disable_validator.is_some_and(|id| !condition_ok(id))
            || status.remove_validator.is_some_and(|id| !condition_ok(id))
        {
            unsupported.push(RuntimeUnsupported::Status(engine_schema::StatusId(
                id as u32,
            )));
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
        let event_ok = (e.order.is_none() || pre_damage)
            && (e.event != EventKind::PostDealDamage || !e.global)
            && (matches!(
                e.event,
                EventKind::Spawn
                    | EventKind::ProducedFromFactory
                    | EventKind::EnterContainer
                    | EventKind::ExitContainer
                    | EventKind::CounterChanged(_)
                    | EventKind::CustomSignal(_)
            ) || matches!(e.event, EventKind::PeriodicTick(interval) if interval > 0)
                || damage_event
                || e.event == EventKind::ReachTarget);
        let conditions_ok = e
            .conditions
            .iter()
            .copied()
            .all(|condition| primitives::condition_supported(rules, condition, damage_event));
        let entity_subject = match e.event {
            EventKind::Spawn
            | EventKind::ProducedFromFactory
            | EventKind::EnterContainer
            | EventKind::ExitContainer => true,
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
        let supported_effect = |effect, deferred| {
            if e.order.is_some()
                && (deferred
                    || !matches!(
                        effect,
                        Effect::AddCounter { .. }
                            | Effect::SetCounter(..)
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
                Effect::SetCounter(actor, counter, value) => {
                    e.order.is_some()
                        && scope_ok(actor, counter)
                        && values::value_supported(rules, value, true)
                }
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
                                if has_map && rules.tile_effects.iter().any(|def| def.signal == signal)),
                        launch: false,
                    },
                    effect,
                    timer_ok,
                ),
            }
        };
        let effects_ok = effect_validation.event_supported(rules, &e.effects, &supported_effect);
        if !(event_ok && conditions_ok && effects_ok) {
            if status_event {
                for (status_id, status) in rules.statuses.iter().enumerate() {
                    if reachable[status_id]
                        && [status.pulse, status.damage_response]
                            .contains(&Some(EventId(id as u32)))
                    {
                        let error =
                            RuntimeUnsupported::Status(engine_schema::StatusId(status_id as u32));
                        if !unsupported.contains(&error) {
                            unsupported.push(error);
                        }
                    }
                }
            } else {
                unsupported.push(RuntimeUnsupported::Event(EventId(id as u32)));
            }
        }
    }
    unsupported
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
            work.extend(ability.effects.iter().copied().map(Work::Effect));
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
            Work::Effect(Effect::SearchArea(_, _, id) | Effect::Ref(id)) => {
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

fn valid_speed(speed: Option<i64>) -> bool {
    speed.is_some_and(|value| (1..=(1i64 << 32)).contains(&value))
}

#[cfg(test)]
mod tests {
    use super::valid_speed;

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
}
