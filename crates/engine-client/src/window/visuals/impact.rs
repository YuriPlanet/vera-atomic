// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded observer-local impact and moving-trail presentation state.
use super::{Camera, Cue, Handle, Point, RenderFramePacket, VisualConfig, world};
use crate::{
    geometry::{Geometry, Vertex},
    lighting::PointLight,
    project,
};
use engine_map::{CellBounds, CellCoord};
use engine_render_proto::fog::{FogCell, FogView};
use std::collections::{BTreeMap, VecDeque};

const MAX_CUES: usize = 256;
const MAX_SAMPLES: usize = 2048;
const MAX_PER_TRAIL: usize = 32;

#[cfg(test)]
#[path = "impact_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "impact_gpu_tests.rs"]
mod gpu_tests;

#[derive(Clone, Copy)]
struct Impact {
    point: Point,
    frame: u64,
    sequence: u32,
    flash: Option<crate::visuals::FlashStyle>,
    light: Option<(crate::visuals::LightStyle, Point)>,
}

#[derive(Clone, Copy)]
struct Sample {
    point: Point,
    frame: u64,
}

struct Trail {
    style: crate::visuals::TrailStyle,
    samples: VecDeque<Sample>,
    teleport_seq: Option<u64>,
}

#[derive(Default)]
pub(super) struct Impacts {
    pub(super) feedback: super::reaction::Feedback,
    impacts: Vec<Impact>,
    trails: BTreeMap<Handle, Trail>,
}

fn visible(fog: Option<&FogView>, point: Point) -> bool {
    fog.is_none_or(|fog| {
        fog.get((point.x >> 32) as i32, (point.y >> 32) as i32) == FogCell::Visible
    })
}

fn smooth(samples: &VecDeque<Sample>, index: usize) -> Point {
    let point = samples[index].point;
    if index == 0 || index + 1 == samples.len() {
        return point;
    }
    let before = samples[index - 1].point;
    let after = samples[index + 1].point;
    let axis =
        |a: i64, b: i64, c: i64| ((i128::from(a) + 2 * i128::from(b) + i128::from(c)) / 4) as i64;
    Point {
        x: axis(before.x, point.x, after.x),
        y: axis(before.y, point.y, after.y),
        z: axis(before.z, point.z, after.z),
    }
}

fn composite_flash(accumulated: &mut [f32; 4], rgb: [u8; 3], alpha: f32) {
    let remaining = 1.0 - alpha;
    for (target, color) in accumulated[..3].iter_mut().zip(rgb) {
        *target = f32::from(color) / 255.0 * alpha + *target * remaining;
    }
    accumulated[3] = alpha + accumulated[3] * remaining;
}

impl Impacts {
    pub fn reset(&mut self) {
        self.feedback = Default::default();
        self.impacts.clear();
        self.trails.clear();
    }

    pub fn update(
        &mut self,
        frame: &RenderFramePacket,
        cues: &[Cue],
        config: Option<&VisualConfig>,
        bounds: Option<CellBounds>,
    ) {
        let now = frame.frame;
        self.feedback.begin(now);
        self.impacts.retain(|item| {
            let ticks = item
                .flash
                .map_or(0, |s| s.ticks)
                .max(item.light.map_or(0, |(s, _)| s.ticks));
            now.checked_sub(item.frame)
                .is_some_and(|age| age < u64::from(ticks))
        });
        let Some(config) = config else {
            self.feedback = Default::default();
            self.impacts.clear();
            self.trails.clear();
            return;
        };
        for cue in cues {
            let Some(point) = super::cue_effects::cue_point(cue.kind) else {
                continue;
            };
            let cell = CellCoord {
                x: (point.x >> 32) as i32,
                y: (point.y >> 32) as i32,
            };
            if !bounds.is_some_and(|bounds| bounds.index(cell).is_some())
                || !visible(frame.fog.as_ref(), point)
                || cue.frame > now
            {
                continue;
            }
            if cue.frame == now
                && let Some(style) = config.reaction(&cue.kind)
            {
                self.feedback.push(*cue, style);
            }
            let flash = config.flash(&cue.kind);
            let light = config.light(&cue.kind).and_then(|style| {
                let p = match cue.kind {
                    engine_render_proto::fx::CueKind::WeaponFired { aim, .. } if style.at_aim => {
                        aim.position
                    }
                    _ => point,
                };
                visible(frame.fog.as_ref(), p).then_some((style, p))
            });
            let ticks = flash
                .map_or(0, |style| style.ticks)
                .max(light.map_or(0, |(style, _)| style.ticks));
            if now - cue.frame < u64::from(ticks)
                && self.impacts.len() < MAX_CUES
                && !self
                    .impacts
                    .iter()
                    .any(|item| (item.frame, item.sequence) == (cue.frame, cue.sequence))
            {
                self.impacts.push(Impact {
                    point,
                    frame: cue.frame,
                    sequence: cue.sequence,
                    flash,
                    light,
                });
            }
        }
        for trail in self.trails.values_mut() {
            trail.samples.retain(|sample| {
                now.checked_sub(sample.frame)
                    .is_some_and(|age| age < u64::from(trail.style.ticks))
            });
        }
        self.trails.retain(|_, trail| !trail.samples.is_empty());
        if !config.has_trails() {
            self.trails.clear();
            return;
        }
        let mut total: usize = self.trails.values().map(|trail| trail.samples.len()).sum();
        for entity in &frame.entities {
            let Some(style) = config
                .definition(entity.template_id)
                .and_then(|def| def.trail)
            else {
                continue;
            };
            let point = Point {
                x: entity.x,
                y: entity.y,
                z: entity.z,
            };
            if !visible(frame.fog.as_ref(), point) {
                continue;
            }
            if total >= MAX_SAMPLES && !self.trails.contains_key(&entity.handle) {
                continue;
            }
            let trail = self.trails.entry(entity.handle).or_insert_with(|| Trail {
                style,
                samples: VecDeque::new(),
                teleport_seq: entity.teleport_seq,
            });
            trail.style = style;
            if trail.teleport_seq != entity.teleport_seq
                || trail
                    .samples
                    .back()
                    .is_some_and(|sample| now.saturating_sub(sample.frame) > 1)
            {
                total -= trail.samples.len();
                trail.samples.clear();
            }
            trail.teleport_seq = entity.teleport_seq;
            let previous = trail.samples.back().copied();
            if previous.is_some_and(|previous| previous.frame >= now) {
                continue;
            }
            if previous.is_some_and(|previous| previous.point == point) {
                if let Some(sample) = trail.samples.back_mut() {
                    sample.frame = now;
                }
                continue;
            }
            let count = previous.map_or(1, |prev| {
                let dx = i128::from(point.x) - i128::from(prev.point.x);
                let dy = i128::from(point.y) - i128::from(prev.point.y);
                let dz = i128::from(point.z) - i128::from(prev.point.z);
                let max = dx
                    .unsigned_abs()
                    .max(dy.unsigned_abs())
                    .max(dz.unsigned_abs());
                ((max / (u128::from(style.spacing) << 24)).max(1)).min(MAX_PER_TRAIL as u128)
                    as usize
            });
            for index in 1..=count {
                let interpolate = |a: i64, b: i64| -> i64 {
                    (i128::from(a)
                        + (i128::from(b) - i128::from(a)) * index as i128 / count as i128)
                        as i64
                };
                let p = previous.map_or(point, |prev| Point {
                    x: interpolate(prev.point.x, point.x),
                    y: interpolate(prev.point.y, point.y),
                    z: interpolate(prev.point.z, point.z),
                });
                if (trail.samples.len() == MAX_PER_TRAIL || total >= MAX_SAMPLES)
                    && trail.samples.pop_front().is_some()
                {
                    total -= 1;
                }
                if total >= MAX_SAMPLES {
                    break;
                }
                trail.samples.push_back(Sample {
                    point: p,
                    frame: now,
                });
                total += 1;
            }
        }
        self.trails.retain(|_, trail| !trail.samples.is_empty());
    }

    pub fn stamp(
        &self,
        g: &mut Geometry<'_>,
        frame: &RenderFramePacket,
        min: [f32; 2],
        max: [f32; 2],
    ) {
        for item in &self.impacts {
            let Some((style, point)) = item.light else {
                continue;
            };
            let crate::visuals::LightShape::Mask { curve, color } = style.shape else {
                continue;
            };
            let Some(age) = frame.frame.checked_sub(item.frame) else {
                continue;
            };
            let Some(&step) = curve.get(age as usize).filter(|&&v| v > 0) else {
                continue;
            };
            if !visible(frame.fog.as_ref(), point) {
                continue;
            }
            let p = world(point);
            let center = project(p[0], p[1], p[2]);
            let radius = f32::from(step) * 2.;
            if (0..2).all(|i| center[i] + radius >= min[i] && center[i] - radius < max[i]) {
                super::light_stamps::colored_pulse(g, p, step - 1, color);
            }
        }
    }

    pub fn lights(&self, frame: &RenderFramePacket) -> Vec<((u64, u32), PointLight)> {
        self.impacts
            .iter()
            .filter_map(|item| {
                let (style, point) = item.light?;
                let crate::visuals::LightShape::Grid {
                    radius,
                    intensity,
                    color,
                } = style.shape
                else {
                    return None;
                };
                let age = frame.frame.checked_sub(item.frame)?;
                if age >= u64::from(style.ticks) || !visible(frame.fog.as_ref(), point) {
                    return None;
                }
                let fade = 1.0 - age as f32 / f32::from(style.ticks);
                let p = world(point);
                Some((
                    (item.frame, item.sequence),
                    PointLight {
                        position: [p[0], p[1]],
                        visibility: f32::from(radius),
                        intensity: f32::from(intensity) / 100.0 * fade,
                        tint: color
                            .map(|c| f32::from(c) / 255.0 * f32::from(intensity) / 100.0 * fade),
                    },
                ))
            })
            .collect()
    }

    pub fn append_flash(
        &self,
        geometry: &mut Geometry<'_>,
        camera: &Camera,
        tactical: [f32; 4],
        frame: &RenderFramePacket,
    ) {
        let mut accumulated = [0.0; 4];
        for item in &self.impacts {
            let Some(style) = item.flash else {
                continue;
            };
            let Some(age) = frame.frame.checked_sub(item.frame) else {
                continue;
            };
            if age >= u64::from(style.ticks) || !visible(frame.fog.as_ref(), item.point) {
                continue;
            }
            let alpha =
                f32::from(style.strength) / 100.0 * (1.0 - age as f32 / f32::from(style.ticks));
            composite_flash(&mut accumulated, style.color, alpha);
            if let Some(pulse) = style.pulse
                && let Some(pulse_age) = age.checked_sub(u64::from(pulse.at))
                && pulse_age < u64::from(pulse.ticks)
            {
                let alpha = f32::from(pulse.strength) / 100.0
                    * (1.0 - pulse_age as f32 / f32::from(pulse.ticks));
                composite_flash(&mut accumulated, pulse.color, alpha);
            }
        }
        let alpha = accumulated[3];
        if alpha <= 0.0 {
            return;
        }
        let color = [
            accumulated[0] / alpha,
            accumulated[1] / alpha,
            accumulated[2] / alpha,
            alpha,
        ];
        let [x0, y0, x1, y1] = tactical;
        let points = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(|p| camera.world(p));
        let vertices = [0, 1, 2, 0, 2, 3].map(|i| Vertex {
            position: points[i],
            color,
            depth: 0.0,
        });
        geometry.append_overlay(&vertices);
    }

    pub fn append_trails(&self, geometry: &mut Geometry<'_>, now: u64) {
        for trail in self.trails.values() {
            if geometry.skip_saturated_effects() {
                break;
            }
            for (index, newer) in trail.samples.iter().skip(1).enumerate() {
                if geometry.skip_saturated_effects() {
                    break;
                }
                let from = world(smooth(&trail.samples, index));
                let to = world(smooth(&trail.samples, index + 1));
                let p = project(from[0], from[1], from[2]);
                let q = project(to[0], to[1], to[2]);
                let [dx, dy] = [q[0] - p[0], q[1] - p[1]];
                let len = dx.hypot(dy);
                if len < 0.01 {
                    continue;
                }
                let half = f32::from(trail.style.width) * 0.5;
                let n = [-dy / len * half, dx / len * half];
                let corners = [
                    [p[0] + n[0], p[1] + n[1]],
                    [p[0] - n[0], p[1] - n[1]],
                    [q[0] - n[0], q[1] - n[1]],
                    [q[0] + n[0], q[1] + n[1]],
                ];
                let rgb = trail.style.color.map(|c| f32::from(c) / 255.0);
                // Both endpoints fade independently. Apply the first decrement
                // on admission and let the rasterizer interpolate strength and Z.
                let strength = |tick| {
                    let steps = (now.saturating_sub(tick) + 1).min(u64::from(trail.style.ticks));
                    let loss = steps * 256 / u64::from(trail.style.ticks);
                    255u64.saturating_sub(loss) as f32 / 255.
                };
                let alpha = [strength(trail.samples[index].frame), strength(newer.frame)];
                let depths =
                    [from, to].map(|p| geometry.depth_at(p) + f32::from(trail.style.depth_bias));
                let indices = [0, 1, 2, 0, 2, 3];
                let vertices = indices.map(|i| Vertex {
                    position: corners[i],
                    color: [rgb[0], rgb[1], rgb[2], alpha[usize::from(i >= 2)]],
                    depth: depths[usize::from(i >= 2)],
                });
                let fog = indices
                    .map(|i| super::beam::fog_corner(if i < 2 { from } else { to }, corners[i]));
                geometry.append_world_effect(&vertices, &fog);
            }
        }
    }
}

#[test]
fn trail_refusals_ignore_distant_and_faded_segments_at_saturation() {
    let sprites = crate::sprite::SpriteScene::default();
    let mut g = Geometry::empty(&sprites);
    g.audit_effects(&Camera {
        center: [0.; 2],
        zoom: 1.,
        size: [160.; 2],
    });
    g.world_effect_vertices = crate::geometry::MAX_WORLD_EFFECT_VERTICES;
    let mut impacts = Impacts::default();
    let segment = |x: i64, frame| Trail {
        style: crate::visuals::TrailStyle {
            color: [255; 3],
            ticks: 10,
            width: 2,
            spacing: 64,
            depth_bias: 0,
        },
        samples: VecDeque::from([x, x + 1].map(|cell| Sample {
            point: Point {
                x: cell << 32,
                y: 0,
                z: 0,
            },
            frame,
        })),
        teleport_seq: None,
    };
    impacts.trails.insert(Handle(1), segment(1_000, 10));
    impacts.trails.insert(Handle(2), segment(0, 0));
    impacts.append_trails(&mut g, 10);
    assert_eq!(g.effect_refusals(), (0, 0));
    impacts.trails.insert(Handle(3), segment(0, 10));
    impacts.append_trails(&mut g, 10);
    assert_eq!(g.effect_refusals(), (1, 0));
    assert!(g.vertices.is_empty());
}
