// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::AbilityDef;

#[derive(Clone, Copy)]
pub(in crate::events) struct EffectContext {
    pub(in crate::events) has_map: bool,
    pub(in crate::events) entity_subject: bool,
    pub(in crate::events) damage_values: bool,
    pub(in crate::events) self_damage_source: bool,
    pub(in crate::events) launch: bool,
}

fn entity_actor(actor: ActorSelector) -> bool {
    matches!(
        actor,
        ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
    )
}

pub(super) fn tag_actor(actor: ActorSelector) -> bool {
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
}

pub(super) fn condition_supported(
    rules: &Rules,
    condition: Condition,
    damage_context: bool,
) -> bool {
    conditions::supported(rules, condition, &|op| match op {
        Condition::Always | Condition::Chance { .. } => true,
        Condition::SameOwner(a, b) => entity_actor(a) && entity_actor(b),
        Condition::OwnerHasEntityWithTag(_) => true,
        Condition::EntityAlive(actor) => entity_actor(actor),
        Condition::HasStatus(actor, status) => {
            entity_actor(actor) && rules.statuses.get(status.0 as usize).is_some()
        }
        Condition::TriggeredTimesGte(actor, _, count) => {
            count >= 0 && (entity_actor(actor) || actor == ActorSelector::Global)
        }
        Condition::HasTag { actor, .. } => tag_actor(actor),
        Condition::CompareValue { left, right, .. } => {
            values::value_supported(rules, left, damage_context)
                && values::value_supported(rules, right, damage_context)
        }
        _ => false,
    })
}

pub(in crate::events) fn effect_supported(
    rules: &Rules,
    event_rules: &EventRules,
    context: EffectContext,
    effect: Effect,
    timer_ok: impl Fn(ActorSelector, EventId, i64) -> bool,
) -> bool {
    let bound_entity =
        |actor| entity_actor(actor) && (actor != ActorSelector::Self_ || context.entity_subject);
    let value_ok = |value| values::value_supported(rules, value, context.damage_values);
    match effect {
        Effect::VictoryHouse(ActorSelector::Global) => true,
        Effect::DefeatHouse(actor) | Effect::VictoryHouse(actor) => {
            matches!(
                actor,
                ActorSelector::OwnerHouse | ActorSelector::CasterHouse
            )
        }
        Effect::EnterContainer(entity, host) | Effect::AttachEntity(entity, host) => {
            context.has_map && bound_entity(entity) && bound_entity(host)
        }
        Effect::ExitContainer(entity)
        | Effect::DetachEntity(entity)
        | Effect::PlaceBlueprint(entity) => context.has_map && bound_entity(entity),
        Effect::RecordOwner(entity) | Effect::RestoreOwner(entity) => bound_entity(entity),
        Effect::TransferOwner(entity, house) => {
            bound_entity(entity)
                && matches!(
                    house,
                    ActorSelector::OwnerHouse | ActorSelector::CasterHouse
                )
        }
        Effect::TransformEntity(entity, template, inherit) => {
            inherit.0 & !engine_schema::TransformInherit::LIFE_RATIO.0 == 0
                && context.has_map
                && bound_entity(entity)
                && rules
                    .templates()
                    .get(template.0 as usize)
                    .is_some_and(|target| {
                        target
                            .locomotor
                            .and_then(|id| rules.locomotors.get(id.0 as usize))
                            .is_none_or(|locomotor| {
                                locomotor.mode != Some(engine_schema::LocomotorMode::Ballistic)
                            })
                    })
        }
        Effect::SetTag { actor, .. } => tag_actor(actor),
        Effect::AddCounter {
            actor,
            counter,
            delta,
        } => values::counter_supported(rules, actor, counter) && value_ok(delta),
        Effect::SetCounter(actor, counter, value) => {
            values::counter_supported(rules, actor, counter) && value_ok(value)
        }
        Effect::ResetCounter(actor, counter) => values::counter_supported(rules, actor, counter),
        Effect::TransferCounterScaled(from, source, to, destination, factor, limit) => {
            factor > 0
                && limit.is_none_or(|n| n > 0)
                && values::counter_supported(rules, from, source)
                && values::counter_supported(rules, to, destination)
        }
        Effect::TransferTileCounter(id, actor, counter, factor, limit) => {
            context.has_map
                && factor > 0
                && limit.is_none_or(|amount| amount >= 0)
                && rules.tile_resources.get(id.0 as usize).is_some()
                && values::counter_supported(rules, actor, counter)
                && (actor != ActorSelector::Self_ || context.entity_subject)
        }
        Effect::Heal(actor, value) => bound_entity(actor) && value_ok(value),
        Effect::DealDamage(actor, value, warhead, source) => {
            entity_actor(actor)
                && source.is_none_or(|source| {
                    entity_actor(source)
                        && (source != ActorSelector::Self_ || context.self_damage_source)
                })
                && value_ok(value)
                && warhead.is_none_or(|id| {
                    rules.warheads.get(id.0 as usize).is_some_and(|warhead| {
                        (0..=(16_i64 << 32)).contains(&warhead.cell_spread)
                            && (0..=(1_i64 << 32)).contains(&warhead.percent_at_max)
                            && (context.has_map || warhead.cell_spread == 0)
                    })
                })
        }
        Effect::SearchArea(actor, id, _) => {
            context.has_map
                && bound_entity(actor)
                && rules
                    .search_areas
                    .get(id.0 as usize)
                    .is_some_and(|&area| area_effects::supported(rules, area))
        }
        Effect::ApplyStatus(actor, id) | Effect::RemoveStatus(actor, id) => {
            bound_entity(actor) && rules.statuses.get(id.0 as usize).is_some()
        }
        Effect::ApplyImpulse {
            actor,
            origin,
            locomotor,
            ..
        } => {
            context.has_map
                && bound_entity(actor)
                && bound_entity(origin)
                && locomotor.is_none_or(|id| {
                    rules.locomotors.get(id.0 as usize).is_some_and(|l| {
                        matches!(
                            l.mode,
                            Some(
                                engine_schema::LocomotorMode::Ballistic
                                    | engine_schema::LocomotorMode::Flight
                            )
                        ) && vector_motion::valid_locomotor(l)
                    })
                })
        }
        Effect::ApplyTileEffect(actor, id) => {
            context.has_map
                && bound_entity(actor)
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
        Effect::DestroyEntity(actor) => bound_entity(actor),
        Effect::EnqueueAbility(actor, ability) => {
            context.has_map
                && bound_entity(actor)
                && production::ability_supported(rules, ability, true)
        }
        Effect::SignalAfter(actor, signal, delay)
        | Effect::ResetTimer(actor, signal, delay)
        | Effect::AddTimerDuration(actor, signal, delay) => timer_ok(actor, signal, delay),
        Effect::SignalAfterIf(actor, signal, delay, id) => {
            timer_ok(actor, signal, delay)
                && condition_supported(rules, Condition::Ref(id), context.damage_values)
        }
        Effect::CancelTimer(actor, signal) => timer_ok(actor, signal, 1),
        Effect::SetModifier(actor, source, _, factor) => {
            factor >= 0 && entity_actor(actor) && entity_actor(source)
        }
        Effect::RemoveModifier(actor, source, _) => entity_actor(actor) && entity_actor(source),
        Effect::SpawnEntity(template) => {
            context.launch
                && rules
                    .templates()
                    .get(template.0 as usize)
                    .is_some_and(|def| {
                        def.locomotor
                            .and_then(|id| rules.locomotors.get(id.0 as usize))
                            .is_some_and(projectile::valid_locomotor)
                    })
        }
        _ => false,
    }
}

pub(crate) fn ability_effects_supported(
    rules: &Rules,
    event_rules: &EventRules,
    template: TemplateId,
    ability: &AbilityDef,
    validation: &mut effects::EventValidation,
) -> bool {
    let timer_ok =
        |actor, signal, delay| ability_timer_supported(event_rules, template, actor, signal, delay);
    let context = EffectContext {
        has_map: true,
        entity_subject: true,
        self_damage_source: true,
        damage_values: false,
        launch: true,
    };
    !ability.effects.is_empty()
        && validation.event_supported(rules, &ability.effects, &|effect, _| {
            effect_supported(rules, event_rules, context, effect, timer_ok)
        })
}

pub(in crate::events) fn ability_timer_supported(
    event_rules: &EventRules,
    template: TemplateId,
    actor: ActorSelector,
    signal: EventId,
    delay: i64,
) -> bool {
    delay > 0
        && match actor {
            ActorSelector::Global => event_rules.accepts_signal(None, signal),
            ActorSelector::Self_ | ActorSelector::Source => {
                event_rules.accepts_signal(Some(template), signal)
            }
            ActorSelector::Target => event_rules.templates.iter().any(|buckets| {
                !buckets
                    .get(Bucket::Timer(TimerKind::Signal(signal)))
                    .is_empty()
            }),
            _ => false,
        }
}
