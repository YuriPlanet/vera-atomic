// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

mod insignia;
#[cfg(test)]
pub(super) use insignia::append_scale_pips;
use std::collections::{BTreeSet, HashMap};

use crate::{Camera, geometry::Geometry, project, sprite::SpriteScene};
use engine_render_proto::{Handle, RenderFramePacket, fx::Point};

use super::{effects::append_quad, world};

#[derive(Clone, Copy)]
struct BarAnchor {
    point: [f32; 2],
    depth: f32,
}

pub fn meter_colors(config: Option<&crate::visuals::VisualConfig>) -> Vec<[f32; 3]> {
    config.map_or_else(Vec::new, |config| config.meter_colors())
}

#[cfg(test)]
pub fn append_meters(
    geometry: &mut Geometry,
    camera: &Camera,
    frame: &RenderFramePacket,
    sprites: &SpriteScene,
    colors: &[[f32; 3]],
    (selected, hovered): (&BTreeSet<Handle>, Option<Handle>),
) -> usize {
    let empty = BTreeSet::new();
    append_meters_excluding(
        geometry,
        camera,
        frame,
        sprites,
        (&empty, None),
        colors,
        (selected, hovered),
    )
}

pub fn append_meters_excluding(
    geometry: &mut Geometry,
    camera: &Camera,
    frame: &RenderFramePacket,
    sprites: &SpriteScene,
    (hidden, status): (
        &BTreeSet<Handle>,
        Option<(&super::SceneVisuals, &crate::session::SessionHost)>,
    ),
    colors: &[[f32; 3]],
    (selected, hovered): (&BTreeSet<Handle>, Option<Handle>),
) -> usize {
    let sprite_tops: HashMap<_, _> = sprites
        .instances
        .iter()
        .filter(|s| s.primary)
        .map(|s| (s.entity, s.frame.offset_y as f32))
        .collect();
    let mut meter_anchors: HashMap<_, _> = frame
        .meters
        .iter()
        .map(|meter| (meter.entity, None))
        .collect();
    let mut drawn = 0;
    let mut badges = insignia::Batches::default();
    let status = status.filter(|(scene, _)| {
        scene
            .config()
            .is_some_and(|c| !c.insignia.badges.is_empty() || !c.insignia.pips.is_empty())
    });
    for entity in &frame.entities {
        if hidden.contains(&entity.handle) {
            continue;
        }
        let health = entity.health.filter(|gauge| {
            gauge.maximum > 0
                && (gauge.current < gauge.maximum
                    || selected.contains(&entity.handle)
                    || hovered == Some(entity.handle))
        });
        let meters = meter_anchors.get_mut(&entity.handle);
        if meters.is_none() && health.is_none() && status.is_none() {
            continue;
        }
        let position = world(Point {
            x: entity.x,
            y: entity.y,
            z: entity.z,
        });
        let [x, y] = project(position[0], position[1], position[2]);
        let offset = sprite_tops
            .get(&entity.handle)
            .copied()
            .unwrap_or(-12.0)
            .min(-12.0);
        let mut anchor = BarAnchor {
            point: [x, y + offset - 5.0],
            depth: geometry.depth_at(position) - offset + 2.0,
        };
        let [sx, sy] = camera.screen(anchor.point);
        if sx < -24.0 || sx > camera.size[0] + 24.0 || sy < -24.0 || sy > camera.size[1] + 24.0 {
            continue;
        }
        if let Some((scene, host)) = status {
            badges.observe(
                scene,
                host,
                frame,
                entity,
                anchor.point,
                selected.contains(&entity.handle),
            );
        }
        if let Some(gauge) = health {
            draw_bar(
                geometry,
                &mut anchor,
                ratio(gauge.current, 0, gauge.maximum),
                [0.23, 0.85, 0.16],
            );
            drawn += 1;
        }
        if let Some(meters) = meters {
            *meters = Some(anchor);
        }
    }
    for meter in &frame.meters {
        if meter.max <= meter.min {
            continue;
        }
        if let Some(Some(anchor)) = meter_anchors.get_mut(&meter.entity) {
            let color = colors
                .get(meter.slot as usize)
                .copied()
                .unwrap_or([0.88; 3]);
            draw_bar(
                geometry,
                anchor,
                ratio(meter.value, meter.min, meter.max),
                color,
            );
            drawn += 1;
        }
    }
    if let Some((scene, _)) = status {
        badges.submit(geometry, scene);
    }
    drawn
}

fn ratio(value: i64, min: i64, max: i64) -> f32 {
    let filled = i128::from(value.clamp(min, max)) - i128::from(min);
    let span = i128::from(max) - i128::from(min);
    (filled as f64 / span as f64) as f32
}

fn draw_bar(geometry: &mut Geometry, anchor: &mut BarAnchor, filled: f32, color: [f32; 3]) {
    let [x, y] = anchor.point;
    let left = x - 12.0;
    append_quad(
        geometry,
        [
            [left, y],
            [x + 12.0, y],
            [x + 12.0, y + 3.0],
            [left, y + 3.0],
        ],
        [0.06, 0.06, 0.06, 0.9],
        anchor.depth,
    );
    if filled > 0.0 {
        let right = left + 1.0 + 22.0 * filled;
        let [r, g, b] = color;
        append_quad(
            geometry,
            [
                [left + 1.0, y + 0.5],
                [right, y + 0.5],
                [right, y + 2.5],
                [left + 1.0, y + 2.5],
            ],
            [r, g, b, 1.0],
            anchor.depth,
        );
    }
    anchor.point[1] -= 4.0;
}
