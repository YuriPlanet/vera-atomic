// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::validation::primitives::{EffectContext, ability_timer_supported, effect_supported};
use super::*;
use engine_schema::DestinationSelector;

fn cell_selector(selector: engine_schema::CellSelector) -> engine_schema::CellSelector {
    match selector {
        engine_schema::CellSelector::Actor(value) => {
            engine_schema::CellSelector::Actor(actor(value))
        }
        other => other,
    }
}

// Child is the stable subject of a production ejection, including in an area.
fn actor(actor: ActorSelector) -> ActorSelector {
    if actor == ActorSelector::Child {
        ActorSelector::Self_
    } else {
        actor
    }
}

fn ordinary(effect: Effect) -> Effect {
    match effect {
        Effect::SetTag {
            actor: a,
            tag,
            present,
        } => Effect::SetTag {
            actor: actor(a),
            tag,
            present,
        },
        Effect::AddCounter {
            actor: a,
            counter,
            delta,
        } => Effect::AddCounter {
            actor: actor(a),
            counter,
            delta,
        },
        Effect::VisitOwned(a, t, e) => Effect::VisitOwned(actor(a), t, e),
        Effect::ExploreMap(a, v) => Effect::ExploreMap(actor(a), v),
        Effect::SetMapSight(a, present) => Effect::SetMapSight(actor(a), present),
        Effect::SetMapShroud(a, radius, present) => Effect::SetMapShroud(actor(a), radius, present),
        Effect::VisitContents(a, effect) => Effect::VisitContents(actor(a), effect),
        Effect::VisitAttachmentHost(a, effect) => Effect::VisitAttachmentHost(actor(a), effect),
        Effect::VisitAttachments(a, effect) => Effect::VisitAttachments(actor(a), effect),
        Effect::VisitLinks(a, id, effect) => Effect::VisitLinks(actor(a), id, effect),
        Effect::Distribute(a, id, contact, radius, child) => {
            Effect::Distribute(actor(a), id, contact, radius, child)
        }
        Effect::SearchArea(a, id, effect) => Effect::SearchArea(actor(a), id, effect),
        Effect::SearchCells(a, id, effect) => Effect::SearchCells(cell_selector(a), id, effect),
        Effect::EnqueueAbility(a, id) => Effect::EnqueueAbility(actor(a), id),
        Effect::TransferTileCounter(resource, a, counter, factor, limit) => {
            Effect::TransferTileCounter(resource, actor(a), counter, factor, limit)
        }
        Effect::Heal(a, value) => Effect::Heal(actor(a), value),
        Effect::DealDamage(a, value, warhead, source) => {
            Effect::DealDamage(actor(a), value, warhead, source.map(actor))
        }
        Effect::ApplyTileEffect(a, id) => Effect::ApplyTileEffect(cell_selector(a), id),
        Effect::RevealArea {
            if_hidden,
            beneficiary,
            center,
            radius,
            duration_frames,
        } => Effect::RevealArea {
            if_hidden,
            beneficiary: beneficiary.map(actor),
            center: cell_selector(center),
            radius,
            duration_frames,
        },
        Effect::ShroudArea {
            center,
            radius,
            relation,
        } => Effect::ShroudArea {
            center: cell_selector(center),
            radius,
            relation,
        },
        Effect::AddField(a, id, level, radius) => {
            Effect::AddField(cell_selector(a), id, level, radius)
        }
        Effect::AddTileResource(a, id, amount) => {
            Effect::AddTileResource(cell_selector(a), id, amount)
        }
        Effect::DestroyEntity(a) => Effect::DestroyEntity(actor(a)),
        Effect::SetModifier(a, b, kind, value) => {
            Effect::SetModifier(actor(a), actor(b), kind, value)
        }
        Effect::RemoveModifier(a, b, kind) => Effect::RemoveModifier(actor(a), actor(b), kind),
        Effect::ApplyStatus(a, id) => Effect::ApplyStatus(actor(a), id),
        Effect::RemoveStatus(a, id) => Effect::RemoveStatus(actor(a), id),
        Effect::ApplyImpulse {
            actor: a,
            origin,
            vector,
            radial,
            locomotor,
        } => Effect::ApplyImpulse {
            actor: actor(a),
            origin: actor(origin),
            vector,
            radial,
            locomotor,
        },
        Effect::EnterContainer(a, b) => Effect::EnterContainer(actor(a), actor(b)),
        Effect::ExitContainer(a, stay) => Effect::ExitContainer(actor(a), stay),
        Effect::AttachEntity(a, b) => Effect::AttachEntity(actor(a), actor(b)),
        Effect::LinkEntities(a, b, link) => Effect::LinkEntities(actor(a), actor(b), link),
        Effect::DetachEntity(a, stay) => Effect::DetachEntity(actor(a), stay),
        Effect::PlaceBlueprint(a) => Effect::PlaceBlueprint(actor(a)),
        Effect::TransformEntity(a, id, inherit, offset) => {
            Effect::TransformEntity(actor(a), id, inherit, offset)
        }
        Effect::RecordOwner(a) => Effect::RecordOwner(actor(a)),
        Effect::TransferToTaggedHouse(a, t) => Effect::TransferToTaggedHouse(actor(a), t),
        Effect::BindOwner(a, b, n, r) => Effect::BindOwner(actor(a), actor(b), n, r),
        Effect::ReleaseOwners(a) => Effect::ReleaseOwners(actor(a)),
        Effect::ClaimOwner(a, b) => Effect::ClaimOwner(actor(a), actor(b)),
        Effect::TransferOwner(a, b) => Effect::TransferOwner(actor(a), actor(b)),
        Effect::RestoreOwner(a) => Effect::RestoreOwner(actor(a)),
        other => other,
    }
}

pub(super) fn problem(
    rules: &Rules,
    event_rules: &EventRules,
    ability: AbilityId,
    validation: &mut effects::EventValidation,
) -> Option<RuntimeUnsupportedEffect> {
    let def = rules.abilities.get(ability.0 as usize)?;
    let child = def.produce_entity?;
    let context = EffectContext {
        has_map: true,
        entity_subject: true,
        target_point: true,
        damage_values: false,
        self_damage_source: true,
        launch: false,
        target_entity: true,
        bound_target: false,
        in_area: false,
        owner_change: false,
    };
    let timer_ok = |a, signal, delay| {
        ability_timer_supported(event_rules, Some(child), actor(a), signal, delay)
    };
    validation.event_problem(rules, &def.eject_effect, &|effect, _, in_area| {
        if let Effect::MoveTo(a, destination) = effect {
            return a == ActorSelector::Child
                && destination == DestinationSelector::RallyPoint
                && rules
                    .templates()
                    .get(child.0 as usize)
                    .and_then(|t| t.locomotor)
                    .is_some()
                && def
                    .queue_manager
                    .and_then(|id| rules.queue_managers.get(id.0 as usize))
                    .is_some_and(|m| {
                        m.rally_offset
                            .is_none_or(|(x, y)| (-64..=64).contains(&x) && (-64..=64).contains(&y))
                    });
        }
        effect_supported(
            rules,
            event_rules,
            EffectContext { in_area, ..context },
            ordinary(effect),
            timer_ok,
        )
    })
}
