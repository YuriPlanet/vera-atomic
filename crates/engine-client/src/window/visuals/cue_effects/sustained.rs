// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One endpoint and depth convention for shots and live links. Held beams
//! use the current snapshot, never a cached aim from the opening shot.
use super::*;
use crate::visuals::BeamStyle;

pub(super) fn apply_colors(
    style: &mut BeamStyle,
    config: &VisualConfig,
    e: Option<Entity>,
    boosted: bool,
) {
    if style.house_color {
        let rgb = e
            .and_then(|e| config.representative_color(e.identity.display_house()?))
            .unwrap_or(style.core);
        style.core = rgb;
        style.color = rgb.map(|v| v / 2);
        if !boosted {
            style.supported_width = None
        }
    }
    if boosted && let Some((_, color)) = style.alternate {
        style.color = color;
        style.fork = color;
    }
}

pub(super) fn segment(
    config: &VisualConfig,
    style: BeamStyle,
    base: Point,
    muzzle: Point,
    aim: Point,
    other: Option<Entity>,
) -> Option<beam::Segment> {
    let destination = if let Some(mount) = style.target_muzzle {
        let other = other?;
        config.firing_point(
            other.template_id,
            mount,
            aim,
            other.facing,
            other.turret_facing,
        )?
    } else {
        aim
    };
    let from = world(muzzle);
    let mut to = world(destination);
    to[2] += f32::from(style.target_height) / 256.;
    // Projected elevation changes paint order only, never the actual endpoints.
    let depth = |base: Point, p: [f32; 3]| {
        let [x, y, z] = world(base);
        let elevation = project(x, y, z)[1] - project(p[0], p[1], p[2])[1];
        2. + elevation.max(0.)
    };
    Some(beam::Segment {
        from,
        to,
        lift: [depth(base, from), depth(aim, to)],
    })
}

fn point(e: Entity) -> Point {
    Point {
        x: e.x,
        y: e.y,
        z: e.z,
    }
}

impl SceneVisuals {
    pub(in super::super) fn append_channels(&mut self, frame: &RenderFramePacket) -> usize {
        let Some((config, _)) = &self.assets else {
            return 0;
        };
        let mut dropped = 0;
        self.target_marks.begin(frame);
        for (shooter, ability, victim, mut style) in self.animation.active_channels(frame) {
            if self.hidden_entities.contains(&shooter.handle)
                || self.hidden_entities.contains(&victim.handle)
            {
                continue;
            }
            if self.frame_beams.len() >= MAX_ACTIVE_EFFECTS {
                dropped += 1;
                continue;
            }
            let base = point(shooter);
            let aim = point(victim);
            let facing = shooter
                .turret_facing
                .or_else(|| animation::heading([base.x, base.y], [aim.x, aim.y]));
            let muzzle = config
                .firing_point(shooter.template_id, ability, base, shooter.facing, facing)
                .unwrap_or(base);
            if !self.in_map(muzzle) || !self.in_map(aim) {
                continue;
            }
            if let Some(tint) = style.target_tint {
                self.target_marks.record(&victim, tint);
            }
            apply_colors(&mut style, config, Some(shooter), false);
            if let Some(ray) = segment(config, style, base, muzzle, aim, Some(victim)) {
                self.frame_beams.push((
                    ray,
                    style,
                    shooter.handle.0 ^ victim.handle.0.rotate_left(32),
                ));
            }
        }
        self.target_marks.finish();
        dropped
    }
}
