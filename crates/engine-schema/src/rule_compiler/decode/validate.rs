// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Structural invariants guaranteed by the INI compiler.
use super::*;
use std::collections::BTreeSet;

pub(super) fn validate(t: &TypedTables) -> Result<(), &'static str> {
    if t.ui_bindings.iter().any(|b| !b.valid_clock(t)) {
        return Err("invalid public timer binding");
    }
    if let Some((_, _, reason)) = t.invalid_effect_link() {
        return Err(reason);
    }
    if t.invalid_reserve().is_some() {
        return Err("invalid counter reserve");
    }
    if t.cell_fields.iter().any(|f| !f.valid(&t.events)) {
        return Err("invalid cell field");
    }
    for locomotive in &t.locomotors {
        let vector_mode = matches!(
            locomotive.mode,
            Some(LocomotorMode::Flight | LocomotorMode::Ballistic)
        );
        let ground_like = matches!(
            locomotive.mode,
            Some(LocomotorMode::Ground | LocomotorMode::Teleport)
        );
        let one = 1_i64 << 32;
        if !locomotive.valid_launch_link(&t.data_links)
            || locomotive.mode.is_none()
            || (locomotive.mode == Some(LocomotorMode::Teleport)
                && (locomotive.speed_per_tick != Some(one)
                    || locomotive.turn_speed != MAX_TURN_SPEED
                    || locomotive.speed_by_land != [one; 9]
                    || locomotive.surfaces.0 & (SurfaceMask::GROUND.0 | SurfaceMask::WATER.0) == 0))
            || (ground_like
                && (locomotive.speed_per_tick.is_none()
                    || locomotive.surfaces.0 & (SurfaceMask::GROUND.0 | SurfaceMask::WATER.0) == 0
                    || !locomotive.valid_ground_policy()))
            || !locomotive.valid_ground_policy()
            || locomotive.vector_motion.is_some() != vector_mode
            || locomotive.surfaces.0 == 0
            || locomotive
                .speed_per_tick
                .is_some_and(|speed| !valid_speed_per_tick(speed))
            || !(0..=MAX_TURN_SPEED).contains(&locomotive.turn_speed)
        {
            return Err("invalid locomotor");
        }
        if vector_mode && !locomotive.valid_vector_profile() {
            return Err("invalid vector motion");
        }
    }
    for queue in &t.queue_managers {
        if !matches!(queue.scope, crate::Scope::Entity | crate::Scope::House)
            || !(1..=queue.capacity).contains(&queue.concurrency)
            || queue.capacity > 256
            || !queue.valid_service()
            || queue.service.is_some_and(|s| {
                s.target_filter
                    .is_some_and(|id| id.0 as usize >= t.filters.len())
            })
            || queue.exit_offsets.len() > 256
            || queue
                .exit_offsets
                .iter()
                .any(|&(x, y)| !(-64..=64).contains(&x) || !(-64..=64).contains(&y))
            || queue
                .exit_offsets
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .len()
                != queue.exit_offsets.len()
            || queue
                .rally_offset
                .is_some_and(|(x, y)| !(-64..=64).contains(&x) || !(-64..=64).contains(&y))
        {
            return Err("invalid queue manager");
        }
    }
    if t.data_links
        .iter()
        .any(|link| !link.valid_retention(&t.queue_managers))
    {
        return Err("invalid retained queue");
    }
    if t.invalid_spawn_effect().is_some() {
        return Err("invalid flight manifest or release profile");
    }
    for ability in &t.abilities {
        ability.validate_subject(t)?;
        if !ability.valid_retained_birth(&t.data_links) {
            return Err("invalid retained birth");
        }
        if ability.invalid_timing().is_some() || !ability.valid_placement(&t.queue_managers) {
            return Err("invalid ability timing");
        }
        if !ability.valid_cost_scale(&t.value_exprs, &t.counters) {
            return Err("invalid cost scale");
        }
        if !ability.valid_payment(&t.counters) {
            return Err("invalid ability cost");
        }
        let mut previous = None;
        for step in &ability.cast_steps {
            let step = &t.cast_steps[step.0 as usize];
            if (step.requires_previous() && previous.is_none())
                || !step.valid_point_binding(previous)
            {
                return Err("invalid previous target");
            }
            previous = step.input.or(previous);
        }
    }
    for step in &t.cast_steps {
        if matches!(step.admission, StepAdmission::KnownTerrain(..))
            && (step.input != Some(CastInput::Cell) || step.auto_search_area.is_some())
            || (step.context && step.auto_search_area.is_some())
            || (step.require_visible_status.is_some() && step.input != Some(CastInput::Entity))
            || ((step.admission.requires_approach() || step.context)
                && (step.input != Some(CastInput::Entity) || step.target_filter.is_none()))
            || ((step.auto_search_area.is_some() || step.capture.area().is_some())
                && step.input.is_none())
            || (step.auto_search_origin.is_some() && step.auto_search_area.is_none())
        {
            return Err("invalid automatic cast input");
        }
    }
    let mut priority_index = 0_u32;
    for area in &t.search_areas {
        if !(0..=(64_i64 << 32)).contains(&area.radius) || !(1..=256).contains(&area.max_targets) {
            return Err("invalid search area bounds");
        }
        if area.surface_source != AreaSurfaceSource::Fixed
            && (area.surface_id.is_some()
                || matches!(area.layer, Some(AreaLayer::Air | AreaLayer::Subterranean)))
        {
            return Err("invalid search area surface source");
        }
        match area.shape {
            AreaShape::Cone { cos_half_angle }
                if !(0..=(1_i64 << 32)).contains(&cos_half_angle) =>
            {
                return Err("invalid cone");
            }
            AreaShape::Line { half_width, .. } if !(0..=(64_i64 << 32)).contains(&half_width) => {
                return Err("invalid line");
            }
            _ => {}
        }
        if area.sort_mode == AreaSort::HighestPriority {
            if area.priority_profile != Some(priority_index) {
                return Err("invalid priority profile layout");
            }
            priority_index += 1;
        } else if area.priority_profile.is_some() {
            return Err("unexpected priority profile");
        }
    }
    if priority_index as usize != t.area_priorities.len() {
        return Err("unused priority profile");
    }
    for p in &t.area_priorities {
        if p.templates
            .iter()
            .map(|x| x.0)
            .collect::<BTreeSet<_>>()
            .len()
            != p.templates.len()
            || p.tags.iter().map(|x| x.0).collect::<BTreeSet<_>>().len() != p.tags.len()
        {
            return Err("duplicate priority reference");
        }
    }
    for warhead in &t.warheads {
        if warhead.verses.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return Err("unordered armor factors");
        }
    }
    for status in &t.statuses {
        if status.policy.visibility.is_some_and(|v| v.radius == 0) {
            return Err("invalid status detector radius");
        }
        if status.policy.follow_transform && status.override_locomotor.is_some() {
            return Err("status cannot carry a locomotor override across replacement");
        }
        if status.period.is_some() != status.pulse.is_some()
            || status.period == Some(0)
            || status.duration == Some(0)
            || ((status.override_priority != 0
                || status.policy.cancel_on_move
                || status.landing_facing.is_some())
                && status.override_locomotor.is_none())
            || status.landing_facing.is_some_and(|dir| dir > 7)
            || status.modifiers.windows(2).any(|p| p[0].0 == p[1].0)
            || !status.modifiers.is_sorted_by_key(|entry| entry.0)
        {
            return Err("unordered status modifiers");
        }
    }
    for entity in &t.entities {
        if entity.vision_radius > 64
            || (entity.public_sight && entity.vision_radius == 0)
            || entity.vision_sensors > 64
            || !(0..=(1024_i64 << 32)).contains(&entity.collision_height)
            || entity
                .container_capacity
                .is_some_and(|n| !(1..=256).contains(&n))
            || entity.count_members && entity.container_capacity.is_none()
            || entity.container_max_depth.is_some_and(|n| {
                entity.container_capacity.is_none()
                    || !(1..=crate::EntityDef::MAX_CONTAINER_DEPTH).contains(&n)
            })
            || !(1..=256).contains(&entity.cargo_size)
            || entity.fire_from_host.is_some_and(|x| {
                x.range_bonus > 64
                    || entity.container_capacity.is_none()
                    || x.damage_multiplier <= 0
                    || x.blocked_by
                        .is_some_and(|id| id.0 as usize >= t.statuses.len())
            })
            || entity.container_capacity.is_some_and(|n| n > 256)
            || (entity.nested_fire && entity.container_capacity.is_none() && entity.sling.is_none())
            || entity.sling.as_ref().is_some_and(|s| {
                !(1..=16).contains(&s.capacity)
                    || !(1..=256).contains(&s.size_limit)
                    || s.range > 64
                    || s.require_tags
                        .iter()
                        .any(|tag| tag.0 as usize >= t.tag_count)
            })
            || entity.alternate_flh.len() > 5
            || entity
                .container_size_limit
                .is_some_and(|n| entity.container_capacity.is_none() || !(1..=256).contains(&n))
            || [entity.footprint_adjacent, entity.exit_surfaces]
                .into_iter()
                .flatten()
                .any(|mask| mask.0 == 0 || mask.0 & !3 != 0)
            || entity
                .footprint_surfaces
                .is_some_and(|mask| mask.0 == 0 || mask.0 & !3 != 0)
            || (entity.blueprint && entity.footprint.is_empty())
            || entity.footprint.len() > 256
            || (!entity.footprint.is_empty() && !entity.footprint.contains(&(0, 0)))
            || entity
                .footprint
                .iter()
                .any(|&(x, y)| !(-64..=64).contains(&x) || !(-64..=64).contains(&y))
            || entity
                .footprint
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .len()
                != entity.footprint.len()
            || entity
                .invalid_component(
                    &t.locomotors,
                    &t.statuses,
                    &t.abilities,
                    &t.queue_managers,
                    &t.search_areas,
                )
                .is_some()
            || entity.tags.iter().copied().collect::<BTreeSet<_>>().len() != entity.tags.len()
            || entity
                .abilities
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .len()
                != entity.abilities.len()
        {
            return Err("invalid entity properties");
        }
        entity.validate_passages(t)?;
        if let Some(cycle) = &entity.route_cycle {
            cycle.validate_service()?;
            if cycle.period == 0 {
                return Err("invalid route cycle");
            }
            match &cycle.source {
                RouteCycleSource::TileResources(ids)
                    if ids.is_empty() || ids.len() != cycle.counters.len() =>
                {
                    return Err("invalid route resources");
                }
                RouteCycleSource::EntityFilter { .. } if cycle.counters.len() != 1 => {
                    return Err("invalid route counters");
                }
                _ => {}
            }
            if cycle.counters.iter().any(|id| {
                !entity.counters.contains(id)
                    || t.counters[id.0 as usize].scope != crate::Scope::Entity
            }) || cycle.signal.is_none_or(|id| !entity.events.contains(&id))
            {
                return Err("invalid route cycle");
            }
            match &cycle.source {
                RouteCycleSource::TileResources(ids)
                    if ids.iter().copied().collect::<BTreeSet<_>>().len() != ids.len() =>
                {
                    return Err("duplicate route resources");
                }
                RouteCycleSource::EntityFilter { signal, .. }
                    if !entity.events.contains(signal)
                        || t.events[signal.0 as usize].event != EventOp::CustomSignal(*signal) =>
                {
                    return Err("invalid route signal");
                }
                _ => {}
            }
        }
    }
    for event in &t.events {
        event.validate_watch(t)?;
        if event.order.is_some()
            && !matches!(
                event.event,
                EventOp::PreArmorDamage | EventOp::PreTakeDamage | EventOp::PreFatalDamage
            )
        {
            return Err("invalid event order");
        }
    }
    t.validate_sustains().map_err(|(_, _, msg)| msg)?;
    let mut mounted = vec![Vec::new(); t.events.len()];
    for (id, entity) in t.entities.iter().enumerate() {
        for event in &entity.events {
            mounted[event.0 as usize].push(TemplateId(id as u32));
        }
    }
    if t.events
        .iter()
        .zip(mounted)
        .any(|(e, expected)| e.templates != expected)
    {
        return Err("invalid event template index");
    }
    for c in &t.conditions {
        if usize::from(c.op.is_some())
            + usize::from(!c.all.is_empty())
            + usize::from(!c.any.is_empty())
            + usize::from(c.not.is_some())
            > 1
        {
            return Err("invalid condition composition");
        }
    }
    for e in &t.effects {
        if usize::from(e.op.is_some())
            + usize::from(!e.sequence.is_empty())
            + usize::from(!e.set.is_empty())
            > 1
            || !e.set.is_sorted()
        {
            return Err("invalid effect composition");
        }
    }
    if let Some((_, msg)) = t.invalid_no_cell_signal() {
        return Err(msg);
    }
    for p in &t.cell_placements {
        if p.span.is_some_and(|_| {
            p.house != crate::PlacementHouse::Owner
                || p.alternate.is_some()
                || p.seed != 0
                || p.seed_counter.is_some()
                || p.order != crate::CellPlacementOrder::RowMajor
                || !(2..=64).contains(&p.max_candidates)
                || p.max_existing == 0
        }) || p
            .seed_counter
            .is_some_and(|id| t.counters[id.0 as usize].scope != crate::Scope::Global)
            || p.alternate.is_some_and(|v| {
                v.land_types.0 == 0
                    || v.land_types.0 & !p.land_types.0 != 0
                    || v.land_types == p.land_types
                    || !t.entities[v.template.0 as usize]
                        .tags
                        .contains(&p.count_tag)
            })
            || p.land_types.0 == 0
            || p.max_existing > 20_000
            || !(1..=65_536).contains(&p.max_candidates)
            || !t.entities[p.template.0 as usize]
                .tags
                .contains(&p.count_tag)
        {
            return Err("invalid cell placement");
        }
    }
    for query in &t.cell_queries {
        if query.order.is_local()
            || !query.valid_site()
            || query
                .site
                .is_some_and(|site| site.template.0 as usize >= t.entities.len())
            || query.radius > 64
            || !(1..=65_536).contains(&query.max_candidates)
            || !(1..=256).contains(&query.max_targets)
            || query.land_types.0 == 0
        {
            return Err("invalid cell query");
        }
    }
    for resource in &t.tile_resources {
        if resource.capacity <= 0
            || resource.interval == 0
            || resource
                .growth_batch
                .is_some_and(|b| !b.valid() || resource.growth == 0)
            || resource
                .spread_batch
                .is_some_and(|b| !b.valid() || resource.spread == 0)
            || resource.growth < 0
            || resource.spread < 0
            || resource.cells.len() > 20_000
            || resource.land_types.0 == 0
            || resource
                .cells
                .iter()
                .any(|&(_, _, n)| !(0..=resource.capacity).contains(&n))
            || resource
                .cells
                .windows(2)
                .any(|p| (p[0].1, p[0].0) >= (p[1].1, p[1].0))
        {
            return Err("invalid tile resource");
        }
    }
    for span in &t.surface_spans {
        let width = i64::from(span.to.0) - i64::from(span.from.0) + 1;
        let height = i64::from(span.to.1) - i64::from(span.from.1) + 1;
        if span.surface_id == 0 || !(1..=512).contains(&width) || !(1..=512).contains(&height) {
            return Err("invalid surface span");
        }
    }
    if t.surface_links
        .iter()
        .any(|link| link.from == link.to || link.entry_mask == 0)
    {
        return Err("invalid surface link");
    }
    for table in [
        &t.elevation_model.damage_by_delta,
        &t.elevation_model.range_by_delta,
    ] {
        if table.len() > 256
            || table.iter().any(|&(delta, value)| {
                !(-1024..=1024).contains(&delta) || !(0..=(64_i64 << 32)).contains(&value)
            })
            || table.windows(2).any(|p| p[0].0 >= p[1].0)
        {
            return Err("invalid elevation model");
        }
    }
    for choice in &t.weighted_choices {
        if !choice.valid_draws() || choice.choices.is_empty() || choice.choices.len() > 256 {
            return Err("invalid weighted choice count");
        }
        let mut total = 0_u64;
        for entry in &choice.choices {
            total = total
                .checked_add(entry.weight)
                .ok_or("weighted choice overflow")?;
        }
        if total == 0 {
            return Err("empty weighted choice");
        }
    }
    for expression in &t.value_exprs {
        validate_expression(expression)?;
    }
    for armor in &t.armors {
        let mut parent = armor.parent;
        let mut depth = 1_u16;
        while let Some(id) = parent {
            depth += 1;
            if depth > 256 {
                return Err("armor inheritance depth");
            }
            parent = t.armors[id.0 as usize].parent;
        }
    }
    Ok(())
}
fn validate_expression(expr: &ValueExprDef) -> Result<(), &'static str> {
    if expr.ops.is_empty() || expr.ops.len() > 64 {
        return Err("invalid expression length");
    }
    let mut depths = Vec::new();
    for op in &expr.ops {
        let arity = match op {
            ValueOp::Floor => 1,
            ValueOp::Add
            | ValueOp::Sub
            | ValueOp::Mul
            | ValueOp::Div
            | ValueOp::PowInt
            | ValueOp::Min
            | ValueOp::Max => 2,
            ValueOp::Clamp => 3,
            ValueOp::IfGte => 4,
            _ => 0,
        };
        if depths.len() < arity {
            return Err("invalid expression stack");
        }
        let split = depths.len() - arity;
        let depth = depths.drain(split..).max().unwrap_or(0) + 1;
        if depth > 16 {
            return Err("expression depth limit");
        }
        depths.push(depth);
    }
    if depths.len() != 1 {
        return Err("invalid expression stack");
    }
    Ok(())
}
