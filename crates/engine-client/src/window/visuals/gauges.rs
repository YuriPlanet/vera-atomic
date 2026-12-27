// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

mod brackets;
mod insignia;
#[cfg(test)]
pub(super) use insignia::append_scale_pips;
use std::collections::{BTreeSet, HashMap};

use crate::{Camera, geometry::Geometry, project, sprite::SpriteScene};
use engine_render_proto::{Handle, RenderFramePacket, fx::Point};

use super::{effects::append_quad, world};

impl super::SceneVisuals {
    /// Only the fallback renderer draws a generic selection diamond. Share
    /// the empty/unskinned set and avoid copying the full army on select-all.
    pub(in crate::window) fn fallback_selection<'a>(
        &self,
        frame: &RenderFramePacket,
        selected: &'a BTreeSet<Handle>,
    ) -> std::borrow::Cow<'a, BTreeSet<Handle>> {
        let Some(health) = self
            .config()
            .map(|c| &c.insignia.health)
            .filter(|health| !selected.is_empty() && !health.is_empty())
        else {
            return std::borrow::Cow::Borrowed(selected);
        };
        std::borrow::Cow::Owned(
            frame
                .entities
                .iter()
                .filter(|e| !health.contains_key(&e.template_id) && selected.contains(&e.handle))
                .map(|e| e.handle)
                .collect(),
        )
    }
}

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
        (selected, hovered, None),
    )
}

type MeterFocus<'a, 'f> = (
    &'a BTreeSet<Handle>,
    Option<Handle>,
    Option<&'a mut crate::window::controls::tactical::Hud<'f>>,
);
pub(in crate::window) fn append_meters_excluding(
    geometry: &mut Geometry,
    camera: &Camera,
    frame: &RenderFramePacket,
    sprites: &SpriteScene,
    (hidden, status): (
        &BTreeSet<Handle>,
        Option<(&super::SceneVisuals, &crate::session::SessionHost)>,
    ),
    colors: &[[f32; 3]],
    (selected, hovered, mut hud): MeterFocus<'_, '_>,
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
    let mut brackets = Vec::new();
    let status = status.filter(|(scene, _)| {
        scene.config().is_some_and(|c| {
            !c.insignia.health.is_empty()
                || c.insignia.owner_marks.iter().any(Option::is_some)
                || !c.insignia.badges.is_empty()
                || !c.insignia.cycles.is_empty()
                || !c.insignia.pips.is_empty()
        })
    });
    for entity in &frame.entities {
        if hidden.contains(&entity.handle) {
            continue;
        }
        let bar = status
            .and_then(|(s, _)| Some((s, s.config()?.insignia.health.get(&entity.template_id)?)));
        let chosen = selected.contains(&entity.handle);
        if bar.is_some() && !crate::window::controls::tactical::disclosed(frame, entity) {
            continue;
        }
        let health = entity.health.filter(|gauge| {
            gauge.maximum > 0
                && (bar.is_none() && gauge.current < gauge.maximum
                    || chosen
                    || hovered == Some(entity.handle))
        });
        let meters = meter_anchors.get_mut(&entity.handle);
        let show_group = hud
            .as_ref()
            .is_some_and(|hud| hud.style.groups || hud.producer.is_some())
            && (chosen || hovered == Some(entity.handle));
        if meters.is_none() && health.is_none() && status.is_none() && !show_group {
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
        let bar_y = y + bar.map_or(0., |(_, style)| f32::from(style.shift));
        if let Some((_, style)) = bar {
            anchor.point = [x, bar_y + f32::from(style.offset[1])];
        }
        let [sx, sy] = camera.screen([x, y]);
        let [rx, ry] = bar.map_or([24.; 2], |(_, style)| {
            let extents = style.bracket.map_or([0., 0.], |corners| {
                corners.iter().fold([0f32; 2], |[w, h], [a, b]| {
                    [w.max(f32::from(*a).abs()), h.max(f32::from(*b).abs())]
                })
            });
            [
                (extents[0] + 32.) * camera.zoom,
                (extents[1] + 32. + f32::from(style.rise) + f32::from(style.shift).abs())
                    * camera.zoom,
            ]
        });
        if sx < -rx || sx > camera.size[0] + rx || sy < -ry || sy > camera.size[1] + ry {
            continue;
        }
        if show_group && let Some(hud) = hud.as_deref_mut() {
            hud.producer_label(entity, [sx, sy]);
            hud.number(
                camera,
                entity,
                bar.filter(|(_, b)| b.bracket.is_some())
                    .map_or([x, bar_y], |(_, b)| {
                        std::array::from_fn(|k| {
                            [x, bar_y][k]
                                + f32::from(b.offset[k])
                                + f32::from(b.slots - 1) * f32::from(b.spacing[k])
                        })
                    }),
                bar.and_then(|(_, style)| style.group_offset),
            );
        }
        if let Some((scene, host)) = status {
            let badge = bar
                .and_then(|(_, style)| style.badge_anchor)
                .map_or(anchor.point, |[dx, dy]| {
                    [x + f32::from(dx), y + f32::from(dy)]
                });
            badges.observe(
                scene,
                host,
                frame,
                entity,
                ([x, y], badge),
                (chosen, hovered == Some(entity.handle)),
            );
        }
        if let Some(gauge) = health {
            if let Some((scene, style)) = bar {
                if hud.as_ref().is_some_and(|h| h.health_numbers)
                    && entity
                        .identity
                        .controlled_by(crate::window::sidebar::LOCAL_HOUSE.0)
                {
                    badges.numbers(scene, style, [x, bar_y], (gauge.current, gauge.maximum));
                }
                if chosen && let Some(corners) = style.bracket {
                    let base = geometry.depth_at(position);
                    brackets::append(geometry, &mut brackets, [x, y], base, corners, style.rise);
                }
                if badges.health(
                    scene,
                    style,
                    [x, bar_y],
                    (gauge.current, gauge.maximum),
                    chosen,
                ) {
                    drawn += 1;
                    if let Some(m) = meters {
                        *m = Some(anchor)
                    }
                    continue;
                }
            }
            draw_bar(
                geometry,
                &mut anchor,
                ratio(gauge.current, 0, gauge.maximum),
                match crate::visuals::HealthBar::category(
                    bar.map(|(_, style)| style),
                    gauge.current,
                    gauge.maximum,
                ) {
                    0 => [1., 0., 0.],
                    1 => [1., 1., 0.],
                    _ => [0.23, 0.85, 0.16],
                },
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
