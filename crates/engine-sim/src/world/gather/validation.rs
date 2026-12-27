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
        let movement = entity
            .locomotor
            .and_then(|id| rules.locomotors.get(id.0 as usize))
            .is_some_and(|locomotor| {
                crate::movement::is_ground_mode(locomotor.mode)
                    || (matches!(
                        cycle.source,
                        engine_schema::RouteCycleSource::EntityFilter { .. }
                    ) && locomotor.mode == Some(engine_schema::LocomotorMode::Flight))
            });
        let counters = cycle.counters.iter().all(|id| {
            entity.counters.contains(id)
                && rules.counters().get(id.0 as usize).is_some_and(|counter| {
                    counter.scope == Scope::Entity && counter.min < counter.max
                })
        });
        let resources =
            match &cycle.source {
                engine_schema::RouteCycleSource::TileResources(resources) => {
                    !resources.is_empty()
                        && resources.len() <= 16
                        && resources.len() == cycle.counters.len()
                        && resources.iter().all(|id| {
                            rules
                                .tile_resources
                                .get(id.0 as usize)
                                .is_some_and(|r| cycle.load_ticks == 0 || r.pulse.is_some())
                        })
                }
                engine_schema::RouteCycleSource::EntityFilter { filter, signal } => {
                    let source_filter = costs.get_mut(filter.0 as usize).is_some_and(|cost| {
                        if *cost == usize::MAX {
                            *cost = filter_cost(rules, *filter, conditions).unwrap_or(0);
                        }
                        *cost != 0
                    });
                    source_filter && cycle.counters.len() == 1 && entity.events.contains(signal)
                    && rules.rules().get(signal.0 as usize).is_some_and(|event|
                        matches!(event.event, EventKind::CustomSignal(id) if id == *signal))
                }
            };
        if let Some(id) = cycle.depot.link
            && !crate::data_link::supported(rules, id)
        {
            errors.reject(
                RuntimeUnsupported::Entity(TemplateId(index as u32)),
                None,
                RuntimeUnsupportedReason::Field("unsupported RouteCycle.DepotLink"),
            );
        }
        let filter = costs
            .get_mut(cycle.depot.filter.0 as usize)
            .is_some_and(|cost| {
                let id = cycle.depot.filter;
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
        if let Err(message) = cycle.validate_service() {
            errors.reject(
                RuntimeUnsupported::Entity(TemplateId(index as u32)),
                None,
                RuntimeUnsupportedReason::Field(message),
            );
        }
        if !has_map
            || !movement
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
