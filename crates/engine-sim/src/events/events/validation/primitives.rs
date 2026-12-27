// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[derive(Clone, Copy)]
pub(in crate::events_domain::events) struct EffectContext {
    pub(in crate::events_domain::events) has_map: bool,
    pub(in crate::events_domain::events) entity_subject: bool,
    pub(in crate::events_domain::events) target_point: bool,
    pub(in crate::events_domain::events) damage_values: bool,
    pub(in crate::events_domain::events) self_damage_source: bool,
    pub(in crate::events_domain::events) launch: bool,
    pub(in crate::events_domain::events) target_entity: bool,
    pub(in crate::events_domain::events) bound_target: bool,
    pub(in crate::events_domain::events) in_area: bool,
    pub(in crate::events_domain::events) owner_change: bool,
}

fn snapshot_actor(actor: ActorSelector) -> bool {
    matches!(
        actor,
        ActorSelector::PreviousOwner | ActorSelector::NewOwner
    )
}

fn snapshot_value(rules: &Rules, input: engine_schema::ValueInput) -> bool {
    use engine_schema::{ValueInput, ValueOp};
    match input {
        ValueInput::Integer(_) => false,
        ValueInput::Counter(actor, _) => snapshot_actor(actor),
        ValueInput::Expr(id) => rules.value_exprs.get(id.0 as usize).is_some_and(|def| {
            def.ops.iter().any(|op| match *op {
                ValueOp::HeightAboveSupport(a)
                | ValueOp::FieldLevel(a, _)
                | ValueOp::SiteLevel(a, _)
                | ValueOp::Contributors(a)
                | ValueOp::Hp(a)
                | ValueOp::MaxHp(a)
                | ValueOp::Counter(a, _) => snapshot_actor(a),
                ValueOp::Distance(a, b) | ValueOp::Distance3D(a, b) => {
                    snapshot_actor(a) || snapshot_actor(b)
                }
                _ => false,
            })
        }),
    }
}

pub(super) fn snapshot_condition(rules: &Rules, condition: Condition) -> bool {
    !conditions::supported(rules, condition, &|op| {
        conditions::actor_inputs_available(rules, op, &|actor| !snapshot_actor(actor))
    })
}

pub(super) fn snapshot_effect(rules: &Rules, effect: Effect) -> bool {
    match effect {
        Effect::AddField(_, _, level, _) => snapshot_value(rules, level),
        Effect::VisitOwned(actor, _, _)
        | Effect::SetTag { actor, .. }
        | Effect::ResetCounter(actor, _)
        | Effect::ExploreMap(actor, _)
        | Effect::DefeatHouse(actor)
        | Effect::VictoryHouse(actor) => snapshot_actor(actor),
        Effect::AddCounter { actor, delta, .. }
        | Effect::SetCounter(actor, _, delta)
        | Effect::Heal(actor, delta)
        | Effect::DealDamage(actor, delta, _, _) => {
            snapshot_actor(actor) || snapshot_value(rules, delta)
        }
        Effect::TransferCounterScaled(a, _, b, _, _, _)
        | Effect::ClaimOwner(a, b)
        | Effect::TransferOwner(a, b) => snapshot_actor(a) || snapshot_actor(b),
        Effect::TransferTileCounter(_, actor, _, _, _) => snapshot_actor(actor),
        Effect::SetDamage(value) => snapshot_value(rules, value),
        Effect::SignalAfterIf(_, _, _, id) => snapshot_condition(rules, Condition::Ref(id)),
        _ => false,
    }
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
            | ActorSelector::SourceHouse
            | ActorSelector::PreviousOwner
            | ActorSelector::NewOwner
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
    condition_supported_with_target(rules, condition, damage_context, true, false)
}

pub(super) fn condition_supported_with_target(
    rules: &Rules,
    condition: Condition,
    damage_context: bool,
    target_entity: bool,
    target_point: bool,
) -> bool {
    let actor_ok = |actor| entity_actor(actor) && (actor != ActorSelector::Target || target_entity);
    conditions::supported(rules, condition, &|op| match op {
        Condition::OwnerBound(a) | Condition::OwnerLinksGte(a, _) | Condition::WeaponEngaged(a) => {
            actor_ok(a)
        }
        Condition::HitBy(id) => damage_context && rules.warheads.get(id.0 as usize).is_some(),
        Condition::Always | Condition::Chance { .. } | Condition::FramePhase { .. } => true,
        Condition::SameAlliance(a, b) | Condition::SameOwner(a, b) => {
            a.resolves_owner()
                && b.resolves_owner()
                && (a != ActorSelector::Target && b != ActorSelector::Target || target_entity)
        }
        Condition::CanEnterContainer(a, b) | Condition::Contains(a, b) => {
            actor_ok(a) && actor_ok(b)
        }
        Condition::OwnerHasEntityWithTag(_) => true,
        Condition::OnLand(ActorSelector::TargetCell, _) => target_point,
        Condition::LinkedSurface(actor, _)
        | Condition::ContentTag(actor, ..)
        | Condition::HasContents(actor)
        | Condition::HasAttachments(actor)
        | Condition::InPassRange(actor, _)
        | Condition::OnLand(actor, _)
        | Condition::OnLayer(actor, _)
        | Condition::TransformFits(actor, ..)
        | Condition::NavigationIdle(actor)
        | Condition::EntityAlive(actor) => actor_ok(actor),
        Condition::HasStatus(actor, status) => {
            actor_ok(actor) && rules.statuses.get(status.0 as usize).is_some()
        }
        Condition::TriggeredTimesGte(actor, _, count) => {
            count >= 0
                && (actor_ok(actor)
                    || matches!(
                        actor,
                        ActorSelector::Global
                            | ActorSelector::OwnerHouse
                            | ActorSelector::CasterHouse
                    ))
        }
        Condition::HasTag { actor, .. } => {
            tag_actor(actor) && (actor != ActorSelector::Target || target_entity)
        }
        Condition::CompareValue { left, right, .. } => {
            values::value_supported_with_target(rules, left, damage_context, target_entity)
                && values::value_supported_with_target(rules, right, damage_context, target_entity)
        }
        _ => false,
    })
}

pub(in crate::events_domain::events) fn effect_supported(
    rules: &Rules,
    event_rules: &EventRules,
    context: EffectContext,
    effect: Effect,
    timer_ok: impl Fn(ActorSelector, EventId, i64) -> bool,
) -> bool {
    if !context.owner_change && snapshot_effect(rules, effect) {
        return false;
    }
    let actor_ok =
        |actor| actor != ActorSelector::Target || context.target_entity || context.bound_target;
    let bound_entity = |actor| {
        entity_actor(actor)
            && actor_ok(actor)
            && (actor != ActorSelector::Self_ || context.entity_subject)
    };
    let cell_selector_ok = |selector| match selector {
        engine_schema::CellSelector::Actor(actor) => bound_entity(actor),
        engine_schema::CellSelector::TargetCell => true,
    };
    let counter_ok =
        |actor, counter| actor_ok(actor) && values::counter_supported(rules, actor, counter);
    let value_ok = |value| {
        values::value_supported_in_area(
            rules,
            value,
            context.damage_values,
            context.target_entity || context.in_area,
            context.in_area,
        )
    };
    match effect {
        Effect::ReleaseAirborne(host, id, _) => {
            context.has_map
                && bound_entity(host)
                && rules
                    .locomotors
                    .get(id.0 as usize)
                    .is_some_and(vector_motion::valid_locomotor)
        }
        Effect::EmitAt(actor, _, _, _, _, from) => {
            context.has_map
                && from.is_none_or(|a| {
                    bound_entity(a)
                        || (a == ActorSelector::FootprintCenter && context.entity_subject)
                })
                && match actor {
                    ActorSelector::TargetCell => context.target_point,
                    ActorSelector::Self_ => context.entity_subject,
                    _ => false,
                }
        }
        Effect::SendFlight(..) => context.has_map,
        Effect::PlaceEntity(id) | Effect::ReconcileSpan(id) => {
            context.has_map
                && rules.cell_placements.get(id.0 as usize).is_some_and(|def| {
                    def.span.is_some() == matches!(effect, Effect::ReconcileSpan(_))
                        && match def.order {
                            engine_schema::CellPlacementOrder::NearTarget => {
                                bound_entity(ActorSelector::Target)
                            }
                            engine_schema::CellPlacementOrder::NearSubject => {
                                context.entity_subject
                            }
                            _ => true,
                        }
                        && def.max_candidates > 0
                        && def.max_candidates <= 65_536
                        && def.max_existing <= crate::MAX_ENTITIES as u32
                        && def.land_types.0 != 0
                        && def.land_types.0 & !engine_schema::LandTypeMask::ALL.0 == 0
                        && (def.count_tag.0 as usize) < rules.tag_count()
                        && [Some(def.template), def.alternate.map(|v| v.template)]
                            .into_iter()
                            .flatten()
                            .all(|id| {
                                rules
                                    .templates()
                                    .get(id.0 as usize)
                                    .is_some_and(|template| {
                                        template.tags.contains(&def.count_tag)
                                            && template
                                                .locomotor
                                                .and_then(|id| rules.locomotors.get(id.0 as usize))
                                                .is_none_or(|locomotor| {
                                                    locomotor.mode
                                                        != Some(
                                                            engine_schema::LocomotorMode::Ballistic,
                                                        )
                                                })
                                    })
                            })
                })
        }
        Effect::ChooseWeighted(id) => {
            rules
                .weighted_choices
                .get(id.0 as usize)
                .is_some_and(|def| {
                    def.valid_draws()
                        && !def.choices.is_empty()
                        && def.choices.len() <= 256
                        && def
                            .choices
                            .iter()
                            .try_fold(0_u64, |sum, choice| sum.checked_add(choice.weight))
                            .is_some_and(|total| total > 0)
                        && def
                            .choices
                            .iter()
                            .all(|choice| rules.effects.get(choice.effect.0 as usize).is_some())
                })
        }
        Effect::VictoryHouse(ActorSelector::Global) => true,
        Effect::DefeatHouse(actor) | Effect::VictoryHouse(actor) => {
            matches!(
                actor,
                ActorSelector::OwnerHouse
                    | ActorSelector::CasterHouse
                    | ActorSelector::PreviousOwner
                    | ActorSelector::NewOwner
            )
        }
        Effect::EnterContainer(entity, host) | Effect::AttachEntity(entity, host) => {
            context.has_map && bound_entity(entity) && bound_entity(host)
        }
        Effect::SetAppearance(target, source) => {
            bound_entity(target)
                && match source {
                    engine_schema::AppearanceSource::Copy(actor) => bound_entity(actor),
                    engine_schema::AppearanceSource::Template(id, owner) => {
                        (id.0 as usize) < rules.templates().len()
                            && owner.is_none_or(|o| {
                                bound_entity(o)
                                    || matches!(
                                        o,
                                        ActorSelector::OwnerHouse | ActorSelector::CasterHouse
                                    )
                            })
                    }
                    engine_schema::AppearanceSource::Clear => true,
                }
        }
        Effect::LinkEntities(a, b, link) => {
            bound_entity(a) && bound_entity(b) && (link.0 as usize) < rules.data_links.len()
        }
        Effect::ExitContainer(entity, _)
        | Effect::DetachEntity(entity, _)
        | Effect::PlaceBlueprint(entity) => context.has_map && bound_entity(entity),
        Effect::MoveTo(actor, engine_schema::DestinationSelector::TargetCell) => {
            context.has_map && bound_entity(actor)
        }
        Effect::RecordOwner(entity) | Effect::RestoreOwner(entity) => bound_entity(entity),
        Effect::TransferToTaggedHouse(entity, tag) => {
            bound_entity(entity) && (tag.0 as usize) < rules.tag_count()
        }
        Effect::BindOwner(a, b, n, replace) => {
            bound_entity(a) && bound_entity(b) && n > 0 && (!replace || n == 1)
        }
        Effect::ReleaseOwners(a) => bound_entity(a),
        Effect::ClaimOwner(entity, house) | Effect::TransferOwner(entity, house) => {
            bound_entity(entity)
                && matches!(
                    house,
                    ActorSelector::OwnerHouse
                        | ActorSelector::CasterHouse
                        | ActorSelector::PreviousOwner
                        | ActorSelector::NewOwner
                )
        }
        Effect::TransformEntity(entity, template, inherit, offset) => {
            engine_schema::valid_transform_offset(offset)
                && inherit.1.is_none_or(|id| {
                    counter_ok(entity, id)
                        && rules
                            .templates()
                            .get(template.0 as usize)
                            .is_some_and(|t| t.counters.contains(&id))
                })
                && inherit.0 & !engine_schema::TransformInherit::MASK == 0
                && (!inherit.contains(engine_schema::TransformInherit::CONTENTS)
                    || rules
                        .templates()
                        .get(template.0 as usize)
                        .is_some_and(|t| t.container_capacity.is_some()))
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
        Effect::SetTag { actor, .. } => tag_actor(actor) && actor_ok(actor),
        Effect::AddCounter {
            actor,
            counter,
            delta,
        } => counter_ok(actor, counter) && value_ok(delta),
        Effect::SetCounter(actor, counter, value) => counter_ok(actor, counter) && value_ok(value),
        Effect::ResetCounter(actor, counter) => counter_ok(actor, counter),
        Effect::TransferCounterScaled(from, source, to, destination, factor, terms) => {
            factor > 0
                && terms.valid(source, destination, rules.counters())
                && terms.scale.is_none_or(|(id, c)| {
                    to.accepts_scaled_credit()
                        && counter_ok(to, c)
                        && value_ok(engine_schema::ValueInput::Expr(id))
                })
                && counter_ok(from, source)
                && counter_ok(to, destination)
                && rules.counters[destination.0 as usize]
                    .reserve
                    .as_ref()
                    .and_then(|r| {
                        r.items
                            .iter()
                            .find(|i| i.stock == source || i.inputs.contains(&source))
                    })
                    .is_none_or(|i| i64::from(i.price) == factor)
        }
        Effect::TransferTileCounter(id, actor, counter, factor, limit) => {
            context.has_map
                && factor > 0
                && limit.is_none_or(|amount| amount >= 0)
                && rules.tile_resources.get(id.0 as usize).is_some()
                && counter_ok(actor, counter)
                && (actor != ActorSelector::Self_ || context.entity_subject)
        }
        Effect::Heal(actor, value) => bound_entity(actor) && value_ok(value),
        Effect::DealDamage(actor, value, warhead, source) => {
            entity_actor(actor)
                && actor_ok(actor)
                && source.is_none_or(|source| {
                    entity_actor(source)
                        && (source != ActorSelector::Target || context.target_entity)
                        && (source != ActorSelector::Self_ || context.self_damage_source)
                })
                && value_ok(value)
                && warhead.is_none_or(|id| rules.warheads.get(id.0 as usize).is_some())
        }
        Effect::VisitOwned(actor, t, _) => {
            (bound_entity(actor)
                || matches!(
                    actor,
                    ActorSelector::OwnerHouse
                        | ActorSelector::CasterHouse
                        | ActorSelector::PreviousOwner
                        | ActorSelector::NewOwner
                ))
                && (t.0 as usize) < rules.tag_count()
        }
        Effect::ExploreMap(actor, _) => {
            context.has_map
                && (bound_entity(actor)
                    || matches!(
                        actor,
                        ActorSelector::OwnerHouse
                            | ActorSelector::CasterHouse
                            | ActorSelector::SourceHouse
                            | ActorSelector::PreviousOwner
                            | ActorSelector::NewOwner
                    ))
        }
        Effect::Notify(_, actor, tag) => {
            bound_entity(actor) && (tag.0 as usize) < rules.tag_count()
        }
        Effect::SetMapSight(actor, _) => context.has_map && bound_entity(actor),
        Effect::SetMapShroud(actor, radius, _) => {
            context.has_map && radius <= 64 && bound_entity(actor)
        }
        Effect::VisitContents(actor, _)
        | Effect::VisitAttachmentHost(actor, _)
        | Effect::VisitAttachments(actor, _) => bound_entity(actor),
        Effect::VisitLinks(actor, id, _) => {
            bound_entity(actor) && rules.data_links.get(id.0 as usize).is_some()
        }
        Effect::Distribute(actor, id, _, _, _) | Effect::SearchArea(actor, id, _) => {
            if let Effect::Distribute(_, _, contact, radius, _) = effect
                && (radius > 64
                    || !rules
                        .search_areas
                        .get(contact.0 as usize)
                        .is_some_and(|&area| {
                            area.max_targets == 1 && area_effects::supported(rules, area)
                        }))
            {
                return false;
            }
            context.has_map
                && (bound_entity(actor)
                    || actor == ActorSelector::TargetCell && context.target_point
                    || actor == ActorSelector::FootprintCenter && context.entity_subject)
                && rules
                    .search_areas
                    .get(id.0 as usize)
                    .is_some_and(|&area| area_effects::supported(rules, area))
        }
        Effect::SearchCells(selector, id, _) => {
            context.has_map
                && cell_selector_ok(selector)
                && rules.cell_queries.get(id.0 as usize).is_some_and(|query| {
                    query.valid_site()
                        && query.site.is_none_or(|site| {
                            rules.templates().get(site.template.0 as usize).is_some()
                        })
                        && query.radius <= 64
                        && (1..=65_536).contains(&query.max_candidates)
                        && (1..=256).contains(&query.max_targets)
                        && query.land_types.0 != 0
                        && query.land_types.0 & !engine_schema::LandTypeMask::ALL.0 == 0
                        && match query.resource_filter {
                            engine_schema::CellResourceFilter::Present(id)
                            | engine_schema::CellResourceFilter::Absent(id) => {
                                rules.tile_resources.get(id.0 as usize).is_some()
                            }
                            _ => true,
                        }
                })
        }
        Effect::RevealArea {
            center,
            radius,
            beneficiary,
            ..
        } => {
            context.has_map
                && radius <= 64
                && cell_selector_ok(center)
                && beneficiary.is_none_or(bound_entity)
        }
        Effect::ShroudArea {
            center,
            radius,
            relation,
        } => {
            context.has_map
                && radius <= 64
                && cell_selector_ok(center)
                && relation != engine_schema::Relation::Neutral
        }
        Effect::AddField(selector, id, amount, radius) => {
            context.has_map
                && radius <= 64
                && (cell_selector_ok(selector)
                    || selector
                        == engine_schema::CellSelector::Actor(ActorSelector::FootprintCenter)
                        && context.entity_subject)
                && value_ok(amount)
                && rules
                    .cell_fields
                    .get(id.0 as usize)
                    .is_some_and(|f| f.valid(&rules.events))
        }
        Effect::AddTileResource(selector, id, amount) => {
            context.has_map
                && cell_selector_ok(selector)
                && amount > 0
                && rules.tile_resources.get(id.0 as usize).is_some()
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
                && (origin != ActorSelector::Target || context.target_entity)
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
        Effect::ApplyTileEffect(selector, id) => {
            context.has_map
                && cell_selector_ok(selector)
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
        Effect::SetLinkedSurface(actor, ..) => bound_entity(actor),
        Effect::SetSurfaceSpan(id, _, _) => {
            context.has_map && rules.surface_spans.get(id.0 as usize).is_some()
        }
        Effect::DestroyEntity(actor) => bound_entity(actor),
        Effect::EnqueueAbility(actor, ability) => {
            let Some(def) = rules.abilities.get(ability.0 as usize) else {
                return false;
            };
            if def.queue_manager.is_none() {
                let subject_ok = match def.activation.subject {
                    engine_schema::AbilitySubject::House => matches!(
                        actor,
                        ActorSelector::OwnerHouse | ActorSelector::CasterHouse
                    ),
                    engine_schema::AbilitySubject::Entity => bound_entity(actor),
                };
                return context.has_map
                    && subject_ok
                    && actor_ok(actor)
                    && def.search_area.is_none()
                    && def.produce_entity.is_none()
                    && def.cast_steps.iter().all(|id| {
                        rules
                            .cast_steps
                            .get(id.0 as usize)
                            .is_some_and(|step| step.input.is_none())
                    })
                    && abilities::validate_active_ability(rules, ability, true).is_ok();
            }
            context.has_map
                && bound_entity(actor)
                && production::ability_supported(rules, ability, true)
                && (rules.abilities[ability.0 as usize].search_area.is_some()
                    || abilities::validate_automatic_cast_fields(
                        rules,
                        ability,
                        context.has_map,
                        crate::abilities_domain::validation::ValidationContext::QueueLane,
                    )
                    .is_ok())
        }
        Effect::SignalAfter(actor, signal, delay)
        | Effect::ResetTimer(actor, signal, delay)
        | Effect::AddTimerDuration(actor, signal, delay) => {
            actor_ok(actor) && timer_ok(actor, signal, delay)
        }
        Effect::SignalAfterIf(actor, signal, delay, id) => {
            actor_ok(actor)
                && timer_ok(actor, signal, delay)
                && condition_supported_with_target(
                    rules,
                    Condition::Ref(id),
                    context.damage_values,
                    context.target_entity,
                    context.target_point,
                )
        }
        Effect::SetTimerPaused(actor, signal, _) | Effect::CancelTimer(actor, signal) => {
            actor_ok(actor) && timer_ok(actor, signal, 1)
        }
        Effect::SetModifier(actor, source, _, factor) => {
            (match factor {
                engine_schema::ModifierFactor::Fixed(bits) => bits >= 0,
                engine_schema::ModifierFactor::Expr(id) => {
                    value_ok(engine_schema::ValueInput::Expr(id))
                }
            }) && entity_actor(actor)
                && actor_ok(actor)
                && entity_actor(source)
                && (source != ActorSelector::Target || context.target_entity)
        }
        Effect::RemoveModifier(actor, source, _) => {
            entity_actor(actor)
                && actor_ok(actor)
                && entity_actor(source)
                && (source != ActorSelector::Target || context.target_entity)
        }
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

pub(in crate::events_domain::events) fn ability_timer_supported(
    event_rules: &EventRules,
    template: Option<TemplateId>,
    actor: ActorSelector,
    signal: EventId,
    delay: i64,
) -> bool {
    delay > 0
        && match actor {
            ActorSelector::Global | ActorSelector::OwnerHouse | ActorSelector::CasterHouse => {
                event_rules.accepts_signal(None, signal)
            }
            ActorSelector::Self_ | ActorSelector::Source => {
                template.is_some() && event_rules.accepts_signal(template, signal)
            }
            ActorSelector::Target => event_rules.templates.iter().any(|buckets| {
                !buckets
                    .get(Bucket::Timer(TimerKind::Signal(signal)))
                    .is_empty()
            }),
            _ => false,
        }
}
