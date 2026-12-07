// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn typed_enqueue_reason(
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
pub(super) fn reachable_statuses(rules: &Rules) -> (Vec<bool>, Vec<bool>) {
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
pub(super) fn status_value_supported(rules: &Rules, input: ValueInput) -> bool {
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

pub(super) fn valid_ground_motion(locomotor: &engine_schema::LocomotorDef) -> bool {
    locomotor.nav_clearance > 0
        && locomotor.turn_rate <= 32768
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
pub(super) fn valid_speed(speed: Option<i64>) -> bool {
    speed.is_some_and(|value| (1..=(1i64 << 32)).contains(&value))
}

pub(super) fn valid_contact(rules: &Rules, locomotor: &engine_schema::LocomotorDef) -> bool {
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
