// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Capability checks belong to the executor, not the static compiler.
pub(crate) fn compute_unsupported(
    rules: &Rules,
    event_rules: &EventRules,
    has_map: bool,
) -> Vec<RuntimeUnsupported> {
    let mut unsupported = Vec::new();
    for (id, e) in rules.templates().iter().enumerate() {
        let ballistic = e
            .locomotor
            .and_then(|id| rules.locomotors.get(id.0 as usize))
            .is_some_and(|l| l.mode == Some(engine_schema::LocomotorMode::Ballistic));
        if e.components.iter().any(|c| {
            !matches!(
                c,
                Component::Transform
                    | Component::Counters
                    | Component::EcaHost
                    | Component::Vitality
                    | Component::UiBindings
                    | Component::Weapons
                    | Component::Appearance
            ) && !(has_map && matches!(c, Component::CommandQueue))
                && !(*c == Component::Collider && ballistic)
        }) || e
            .counters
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
            || !super::weapons::supported(rules, e, has_map)
            || !e.abilities.is_empty()
            || e.alpha.is_some()
            || e.collider_enabled.is_some()
        {
            unsupported.push(RuntimeUnsupported::Entity(TemplateId(id as u32)));
        }
    }
    let actor_ok = |actor| {
        matches!(
            actor,
            ActorSelector::Self_
                | ActorSelector::OwnerHouse
                | ActorSelector::CasterHouse
                | ActorSelector::OwnerAlliance
                | ActorSelector::OwnerSide
                | ActorSelector::Global
                | ActorSelector::Source
                | ActorSelector::Target
        )
    };
    let scope_ok = |actor, counter: CounterId| {
        rules.counters().get(counter.0 as usize).is_some_and(|c| {
            matches!(
                (actor, c.scope),
                (ActorSelector::Self_, Scope::Entity)
                    | (ActorSelector::Source | ActorSelector::Target, Scope::Entity)
                    | (ActorSelector::OwnerHouse, Scope::House)
                    | (ActorSelector::CasterHouse, Scope::House)
                    | (ActorSelector::OwnerAlliance, Scope::Ally)
                    | (ActorSelector::Global, Scope::Global)
            )
        })
    };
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
                    actor_ok(actor)
                        && !matches!(actor, ActorSelector::Source | ActorSelector::Target)
                }
                Condition::CompareCounter { actor, counter, .. } => {
                    actor_ok(actor)
                        && !matches!(actor, ActorSelector::Source | ActorSelector::Target)
                        && scope_ok(actor, counter)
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
    let mut effect_validation = effects::EventValidation::default();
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
        let event_ok = (e.event != EventKind::PostDealDamage || !e.global)
            && (matches!(
                e.event,
                EventKind::Spawn | EventKind::CounterChanged(_) | EventKind::CustomSignal(_)
            ) || matches!(e.event, EventKind::PeriodicTick(interval) if interval > 0)
                || damage_event
                || e.event == EventKind::ReachTarget);
        let supported_primitive = |condition, allow_damage_context| match condition {
            Condition::Always => true,
            Condition::EntityAlive(actor) => matches!(
                actor,
                ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
            ),
            Condition::TriggeredTimesGte(actor, _, count) => {
                count >= 0
                    && matches!(
                        actor,
                        ActorSelector::Self_
                            | ActorSelector::Global
                            | ActorSelector::Source
                            | ActorSelector::Target
                    )
            }
            Condition::HasTag { actor, .. } => actor_ok(actor),
            Condition::CompareCounter { actor, counter, .. } => {
                actor_ok(actor) && scope_ok(actor, counter)
            }
            Condition::CompareValue { left, right, .. } => {
                values::value_supported(rules, left, allow_damage_context)
                    && values::value_supported(rules, right, allow_damage_context)
            }
            _ => false,
        };
        let condition_with_context = |condition, allowed| {
            conditions::supported(rules, condition, &|op| supported_primitive(op, allowed))
        };
        let supported_condition = |condition| condition_with_context(condition, damage_event);
        let conditions_ok = e.conditions.iter().copied().all(supported_condition);
        let entity_subject = match e.event {
            EventKind::Spawn => true,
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
        let supported_effect = |effect, staged: bool| {
            match effect {
            Effect::SearchArea(actor, id, _) => {
                has_map
                    && matches!(
                        actor,
                        ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                    )
                    && (actor != ActorSelector::Self_ || entity_subject)
                    && rules
                        .search_areas
                        .get(id.0 as usize)
                        .is_some_and(|&area| area_effects::supported(rules, area))
            }
            Effect::SetTag { actor, .. } => actor_ok(actor),
            Effect::AddCounter { actor, counter, .. } => {
                actor_ok(actor) && scope_ok(actor, counter)
            }
            Effect::AddCounterValue(actor, counter, value) => {
                actor_ok(actor)
                    && scope_ok(actor, counter)
                    && values::value_supported(rules, value, damage_event && !staged)
            }
            Effect::ApplyStatus(actor, id) | Effect::RemoveStatus(actor, id) => {
                matches!(
                    actor,
                    ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                ) && (actor != ActorSelector::Self_ || entity_subject)
                    && rules.statuses.get(id.0 as usize).is_some()
            }
            Effect::ApplyTileEffect(actor, id) => {
                has_map
                    && actor_ok(actor)
                    && (actor != ActorSelector::Self_ || entity_subject)
                    && matches!(
                        actor,
                        ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                    )
                    && rules.tile_effects.get(id.0 as usize).is_some_and(|def| {
                        def.duration > 0
                            && def.interval > 0
                            && (event_rules.accepts_signal(None, def.signal)
                                || event_rules.templates.iter().any(|buckets| {
                                    !buckets
                                        .get(Bucket::Timer(TimerKind::Signal(def.signal)))
                                        .is_empty()
                                }))
                    })
            }
            Effect::Heal(actor, value) => {
                matches!(actor, ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target)
                    && (actor != ActorSelector::Self_ || entity_subject)
                    && values::value_supported(rules, value, damage_event && !staged)
            }
            Effect::DealDamage(actor, _, warhead) => {
                actor_ok(actor)
                    && matches!(
                        actor,
                        ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                    )
                    && warhead.is_none_or(|id| {
                        rules.warheads.get(id.0 as usize).is_some_and(|warhead| {
                            (0..=(16_i64 << 32)).contains(&warhead.cell_spread)
                                && (0..=(1_i64 << 32)).contains(&warhead.percent_at_max)
                                && (has_map || warhead.cell_spread == 0)
                        })
                    })
            }
            Effect::DealDamageValue(actor, value, warhead, source) => {
                actor_ok(actor)
                    && matches!(
                        actor,
                        ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                    )
                    && source.is_none_or(|source| {
                        matches!(
                            source,
                            ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                        ) && (source != ActorSelector::Self_
                            || entity_subject
                            || matches!(e.event, EventKind::CustomSignal(signal)
                                if has_map && rules.tile_effects.iter().any(|def| def.signal == signal)))
                    })
                    && values::value_supported(rules, value, damage_event && !staged)
                    && warhead.is_none_or(|id| {
                        rules.warheads.get(id.0 as usize).is_some_and(|warhead| {
                            (0..=(16_i64 << 32)).contains(&warhead.cell_spread)
                                && (0..=(1_i64 << 32)).contains(&warhead.percent_at_max)
                                && (has_map || warhead.cell_spread == 0)
                        })
                    })
            }
            Effect::SetDamage(value) => {
                !staged
                    && matches!(
                        e.event,
                        EventKind::PreArmorDamage
                            | EventKind::PreTakeDamage
                            | EventKind::PreFatalDamage
                    )
                    && values::value_supported(rules, value, true)
            }
            Effect::RedirectDamageToCounter(
                ActorSelector::Self_,
                counter,
                armor,
                cap,
                penetration,
                _,
            ) => {
                !staged
                    && e.event == EventKind::PreArmorDamage
                    && scope_ok(ActorSelector::Self_, counter)
                    && rules.armors.get(armor.0 as usize).is_some()
                    && cap >= 0
                    && (0..=(1_i64 << 32)).contains(&penetration)
            }
            Effect::InterceptDamageToCounter(ActorSelector::Self_, counter) => {
                !staged
                    && e.event == EventKind::PreTakeDamage
                    && scope_ok(ActorSelector::Self_, counter)
            }
            Effect::PreventDeath => !staged && e.event == EventKind::PreFatalDamage,
            Effect::DestroySelf => e.event == EventKind::ReachTarget && !e.global,
            Effect::DestroyEntity(actor) => {
                matches!(
                    actor,
                    ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                ) && (actor != ActorSelector::Self_ || entity_subject)
            }
            Effect::SignalAfter(actor, signal, delay) => timer_ok(actor, signal, delay),
            Effect::SignalAfterIf(actor, signal, delay, id) => {
                timer_ok(actor, signal, delay)
                    && condition_with_context(Condition::Ref(id), damage_event && !staged)
            }
            Effect::ResetTimer(actor, signal, delay)
            | Effect::AddTimerDuration(actor, signal, delay) => timer_ok(actor, signal, delay),
            Effect::CancelTimer(actor, signal) => timer_ok(actor, signal, 1),
            Effect::SetModifier(actor, source, _, factor) => {
                factor >= 0
                    && [actor, source].into_iter().all(|a| {
                        matches!(
                            a,
                            ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                        )
                    })
            }
            Effect::RemoveModifier(actor, source, _) => [actor, source].into_iter().all(|a| {
                matches!(
                    a,
                    ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                )
            }),
            _ => false,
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
fn status_value_supported(rules: &Rules, id: engine_schema::ValueExprId) -> bool {
    use engine_schema::ValueOp;
    let available = |actor| !matches!(actor, ActorSelector::Source | ActorSelector::Target);
    values::value_supported(rules, id, false)
        && rules.value_exprs[id.0 as usize]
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
