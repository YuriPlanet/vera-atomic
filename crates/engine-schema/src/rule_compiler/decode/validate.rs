// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Structural invariants guaranteed by the INI compiler.
use super::*;
use std::collections::BTreeSet;

pub(super) fn validate(t: &TypedTables) -> Result<(), &'static str> {
    for locomotive in &t.locomotors {
        let vector_mode = matches!(
            locomotive.mode,
            Some(LocomotorMode::Flight | LocomotorMode::Ballistic)
        );
        let ground_mode = locomotive.mode == Some(LocomotorMode::Ground);
        if locomotive.acceleration < 0
            || !(1..=(1_i64 << 31)).contains(&locomotive.corner_arc_radius)
            || locomotive.deceleration < 0
            || locomotive.slowdown_distance < 0
            || (!ground_mode
                && (locomotive.corner_arc != CornerArc::None
                    || locomotive.corner_arc_radius != 1_i64 << 31
                    || locomotive.acceleration != 0
                    || locomotive.deceleration != 0
                    || locomotive.slowdown_distance != 0))
            || (locomotive.corner_arc != CornerArc::None
                && locomotive.sub_cell_slots != SubCellSlots::One)
            || locomotive.vector_motion.is_some() != vector_mode
            || locomotive.surfaces.0 == 0
            || locomotive.nav_clearance == 0
            || locomotive.turn_rate > 32768
            || locomotive.move_while_turning_angle > 32768
            || !(1..=(1_i64 << 32)).contains(&locomotive.corner_speed_factor)
            || locomotive.uphill_speed_factor <= 0
            || locomotive.downhill_speed_factor <= 0
            || locomotive
                .speed
                .is_some_and(|speed| !valid_compiled_locomotor_speed(speed))
            || locomotive
                .speed_by_land
                .iter()
                .any(|speed| !(0..=(16_i64 << 32)).contains(speed))
        {
            return Err("invalid locomotor");
        }
        if let Some(motion) = &locomotive.vector_motion
            && (motion.blocked_by_tags.len() > MAX_COLLISION_TAGS
                || motion
                    .blocked_by_tags
                    .windows(2)
                    .any(|pair| pair[0] >= pair[1])
                || !(0..=(64_i64 << 32)).contains(&motion.circling_radius)
                || (motion.circling_radius > 0 && locomotive.mode != Some(LocomotorMode::Flight))
                || motion.min_speed < 0
                || motion.min_speed > locomotive.speed.unwrap_or(1_i64 << 32)
                || motion.acceleration < 0
                || !(0..=(1_i64 << 32)).contains(&motion.drag)
                || motion.gravity < 0
                || motion.max_fall_speed < 0
                || !(0..=(1_i64 << 32)).contains(&motion.turn_rate)
                || motion.preferred_height < 0
                || motion.lift_rate < 0
                || motion.homing_altitude < 0
                || !(0..=(64_i64 << 32)).contains(&motion.scatter)
                || motion.lifetime.is_some_and(|n| !(1..=65535).contains(&n))
                || motion.flight_time > 65535
                || (motion.ballistic_aim
                    && (motion.flight_time == 0
                        || motion.lifetime.is_some_and(|n| motion.flight_time > n))))
        {
            return Err("invalid vector motion");
        }
    }
    for queue in &t.queue_managers {
        if queue
            .scope
            .is_some_and(|scope| !matches!(scope, crate::Scope::Entity | crate::Scope::House))
            || queue.concurrency.is_some_and(|n| !(1..=256).contains(&n))
            || queue.capacity.is_some_and(|n| !(1..=256).contains(&n))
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
    for ability in &t.abilities {
        if !(1..=256).contains(&ability.burst)
            || (ability.burst > 1 && ability.burst_delay == 0)
            || ability.cooldown.is_some_and(|x| x < 0)
            || ability.charge_time.is_some_and(|x| x < 0)
        {
            return Err("invalid ability timing");
        }
        if let Some(cost) = ability.cost
            && (cost.amount <= 0
                || ability.cost_mode.is_none()
                || !matches!(
                    t.counters[cost.counter.0 as usize].scope,
                    crate::Scope::Entity | crate::Scope::House
                ))
        {
            return Err("invalid ability cost");
        }
        let mut previous = false;
        for step in &ability.cast_steps {
            let step = &t.cast_steps[step.0 as usize];
            if step.auto_search_origin == Some(AutoSearchOrigin::Previous) && !previous {
                return Err("invalid previous target");
            }
            previous |= step.input.is_some();
        }
    }
    for step in &t.cast_steps {
        if (step.auto_search_area.is_some() && step.input.is_none())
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
        match area.shape {
            AreaShape::Cone { cos_half_angle }
                if !(0..=(1_i64 << 32)).contains(&cos_half_angle) =>
            {
                return Err("invalid cone");
            }
            AreaShape::Line { half_width } if !(0..=(64_i64 << 32)).contains(&half_width) => {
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
        if status.period.is_some() != status.pulse.is_some()
            || status.period == Some(0)
            || status.duration == Some(0)
            || (status.override_priority != 0 && status.override_locomotor.is_none())
            || status.modifiers.windows(2).any(|p| p[0].0 == p[1].0)
            || !status.modifiers.is_sorted_by_key(|entry| entry.0)
        {
            return Err("unordered status modifiers");
        }
    }
    for entity in &t.entities {
        if entity.vision_radius > 64
            || !(0..=(1024_i64 << 32)).contains(&entity.collision_height)
            || entity
                .container_capacity
                .is_some_and(|n| !(1..=256).contains(&n))
            || entity
                .footprint_surfaces
                .is_some_and(|mask| mask.0 == 0 || mask.0 & !3 != 0)
            || (entity.blueprint == Some(true) && entity.footprint.is_empty())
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
            || entity.max_hp.is_some_and(|hp| hp < 0)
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
        if let Some(cycle) = &entity.route_cycle {
            if cycle.period == 0 || cycle.depot_filter.is_none() {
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
        if event.order.is_some()
            && !matches!(
                event.event,
                EventOp::PreArmorDamage | EventOp::PreTakeDamage | EventOp::PreFatalDamage
            )
        {
            return Err("invalid event order");
        }
    }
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
    for p in &t.cell_placements {
        if p.house >= 32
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
        if query.radius > 64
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
        if choice.choices.is_empty() || choice.choices.len() > 256 {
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
