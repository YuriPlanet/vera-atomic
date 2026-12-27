// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sample two sweeping half arcs in the authorized local charge clock.
//! Rebuilding the live segments from age keeps pause, interruption and sight gaps stateless.
use super::*;
use crate::visuals::{BeamStyle, ChargeArc, VisualDef};

fn rim(origin: Point, arc: ChargeArc, bearing: u16, step: i32) -> Point {
    let delta = std::f64::consts::PI / f64::from(arc.steps);
    let sector = (f64::from(bearing) * f64::from(arc.steps) / 32768.).round() as i32;
    let (sin, cos) =
        (f64::from((sector + step).rem_euclid(2 * i32::from(arc.steps))) * delta).sin_cos();
    let radius = f64::from(arc.radius) * (1_u64 << 24) as f64;
    Point {
        x: origin.x.saturating_add((cos * radius).round() as i64),
        y: origin.y.saturating_add((sin * radius).round() as i64),
        z: origin.z,
    }
}

pub(super) fn terminal(
    config: &VisualConfig,
    template: u32,
    ability: u32,
    origin: Point,
    aim: Point,
) -> Point {
    let Some(arc) = config
        .definition(template)
        .and_then(|d| d.charge_arcs.iter().find(|a| a.ability.0 == ability))
    else {
        return origin;
    };
    let Some(bearing) = animation::heading([origin.x, origin.y], [aim.x, aim.y]) else {
        return origin;
    };
    rim(origin, *arc, bearing, 0)
}

pub(in super::super) fn sample(
    out: &mut Vec<(beam::Segment, BeamStyle, u64)>,
    config: &VisualConfig,
    def: &VisualDef,
    entity: &Entity,
    sim: &engine_sim::Sim,
) -> usize {
    let Some(id) = engine_sim::EntityId::from_wire(entity.handle.0) else {
        return 0;
    };
    let mut dropped = 0;
    for &arc in &def.charge_arcs {
        let Some((elapsed, Some(bearing))) = sim.charge_action(id, arc.ability) else {
            continue;
        };
        let Some(mut style) = config.fire_style(entity.template_id, arc.ability.0) else {
            continue;
        };
        sustained::apply_colors(&mut style, config, Some(*entity), false);
        let base = Point {
            x: entity.x,
            y: entity.y,
            z: entity.z,
        };
        let origin = config
            .firing_point(
                entity.template_id,
                arc.ability.0,
                base,
                entity.facing,
                Some(bearing),
            )
            .unwrap_or(base);
        // Earlier pairs have the longest afterglow. Only the front pair
        // reaches the muzzle rim immediately before discharge.
        for i in 0..arc.steps {
            let Some(age) = elapsed.checked_sub(u64::from(i) * arc.interval) else {
                break;
            };
            // Keep the newest pair visible for at least one work interval.
            // A one-tick tail would otherwise blink off just before discharge.
            let lifetime = u64::from(arc.steps - i).max(arc.interval);
            if age >= lifetime {
                continue;
            }
            let mut style = style;
            if style.fade {
                let fade = |v| ((u64::from(v) * (2 * lifetime - age)) / (2 * lifetime)) as u8;
                style.core = style.core.map(fade);
                style.color = style.color.map(fade);
            }
            let left = i32::from(arc.steps - i);
            for side in [-1, 1] {
                if out.len() >= MAX_ACTIVE_EFFECTS {
                    dropped += 1;
                    continue;
                }
                let a = rim(origin, arc, bearing, left * side);
                let b = rim(origin, arc, bearing, (left - 1) * side);
                if let Some(ray) = sustained::segment(config, style, base, a, b, None) {
                    out.push((ray, style, entity.handle.0 ^ u64::from(i)));
                }
            }
        }
    }
    dropped
}
