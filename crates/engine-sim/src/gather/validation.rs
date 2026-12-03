// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    EventKind, InitError, Rules, RuntimeUnsupported, RuntimeUnsupportedReason, Scope, TemplateId,
    conditions, target_filter,
};
use engine_schema::FilterId;

const MAX_FILTER_WORK: usize = 8192;

fn filter_cost(
    rules: &Rules,
    id: FilterId,
    conditions: &mut conditions::UiConditions,
) -> Option<usize> {
    let filter = rules.filters.get(id.0 as usize)?;
    if !target_filter::supported(rules, id) {
        return None;
    }
    let base = filter
        .allow_relation
        .len()
        .checked_add(filter.require_tags.len())?
        .checked_add(filter.forbid_tags.len())?;
    let mut budget = MAX_FILTER_WORK.checked_sub(base)?;
    let profile = conditions.button(rules, [&filter.conditions, &[]], |op| {
        target_filter::condition_supported(rules, op)
    });
    let condition_cost = profile.charge(rules, conditions, &mut budget).ok()?;
    base.checked_add(condition_cost).map(|n| n.max(1))
}

pub(super) fn validate(
    rules: &Rules,
    has_map: bool,
    errors: &mut InitError,
    costs: &mut [usize],
    conditions: &mut conditions::UiConditions,
) {
    for (index, entity) in rules.templates().iter().enumerate() {
        let Some(cycle) = &entity.route_cycle else {
            continue;
        };
        let ground = entity
            .locomotor
            .and_then(|id| rules.locomotors.get(id.0 as usize))
            .is_some_and(|locomotor| {
                matches!(
                    locomotor.mode,
                    Some(
                        engine_schema::LocomotorMode::GroundTrack
                            | engine_schema::LocomotorMode::GroundWheel
                            | engine_schema::LocomotorMode::Infantry
                    )
                )
            });
        let counters = cycle.counters.iter().all(|id| {
            entity.counters.contains(id)
                && rules.counters().get(id.0 as usize).is_some_and(|counter| {
                    counter.scope == Scope::Entity && counter.min < counter.max
                })
        });
        let resources = !cycle.resources.is_empty()
            && cycle.resources.len() <= 16
            && cycle.resources.len() == cycle.counters.len()
            && cycle
                .resources
                .iter()
                .all(|id| rules.tile_resources.get(id.0 as usize).is_some());
        let filter = cycle.depot_filter.is_some_and(|id| {
            let Some(cost) = costs.get_mut(id.0 as usize) else {
                return false;
            };
            if *cost == usize::MAX {
                *cost = filter_cost(rules, id, conditions).unwrap_or(0);
            }
            *cost != 0
        });
        let signal = cycle.signal.is_some_and(|id| {
            entity.events.contains(&id)
                && rules.rules().get(id.0 as usize).is_some_and(
                    |event| matches!(event.event, EventKind::CustomSignal(signal) if signal == id),
                )
        });
        if !filter {
            errors.reject(
                RuntimeUnsupported::Entity(TemplateId(index as u32)),
                None,
                RuntimeUnsupportedReason::Field(
                    "route cycle depot filter unsupported or exceeds 8192 work",
                ),
            );
        }
        if !has_map
            || !ground
            || !counters
            || !resources
            || !signal
            || !(1..=1_000_000).contains(&cycle.period)
        {
            errors.reject(
                RuntimeUnsupported::Entity(TemplateId(index as u32)),
                None,
                RuntimeUnsupportedReason::Field("route cycle configuration or map"),
            );
        }
    }
}
