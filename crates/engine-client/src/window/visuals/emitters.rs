// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded observation-local emission; children remain independent effects.
use super::{
    effects::{Effect, Shape},
    observe,
};
use crate::{
    session::SessionHost,
    visuals::{EmitterMode, EmitterStyle, OffsetFacing, VisualAssets, VisualConfig},
};
use engine_render_proto::{AimTarget, Entity, Handle, RenderFramePacket};
use std::collections::BTreeMap;

const MAX_EMITTERS: usize = 20_000;
const Q32: f64 = 4_294_967_296.0;

pub(super) struct Observation<'a> {
    pub frame: &'a RenderFramePacket,
    pub cues: &'a [engine_render_proto::fx::Cue],
    pub config: Option<&'a VisualConfig>,
    pub assets: Option<&'a VisualAssets>,
    pub host: Option<&'a SessionHost>,
    pub terrain: Option<&'a crate::terrain::TerrainIndex>,
    pub alpha: &'a [Option<i64>],
}

#[derive(Clone)]
struct Active {
    template: u32,
    style: EmitterStyle,
    next: u64,
    seen: u64,
}

#[derive(Clone, Default)]
pub(super) struct Emitters {
    active: BTreeMap<(Handle, u8), Active>,
    last_frame: Option<u64>,
    poses: Vec<(Handle, u16, Option<u16>)>,
}

fn position(entity: &Entity) -> [f32; 3] {
    [entity.x, entity.y, entity.z].map(|value| (value as f64 / Q32) as f32)
}

fn enabled(style: &EmitterStyle, entity: &Entity, host: Option<&SessionHost>) -> bool {
    style
        .tag
        .is_none_or(|tag| observe::has_tag(host, entity, tag))
        && style.variant.is_none_or(|(serial, rank, n)| {
            engine_math::mix_u64(entity.handle.0 ^ u64::from(serial).rotate_left(41)) % u64::from(n)
                == u64::from(rank)
        })
        && style.health_at_least.is_none_or(|threshold| {
            entity.health.is_some_and(|health| {
                health.maximum > 0
                    && i128::from(health.current) * 100
                        >= i128::from(health.maximum) * i128::from(threshold)
            })
        })
        && style.health_at_most.is_none_or(|threshold| {
            entity.health.is_some_and(|health| {
                health.maximum > 0
                    && i128::from(health.current) * 100
                        <= i128::from(health.maximum) * i128::from(threshold)
            })
        })
        && style.health_below.is_none_or(|threshold| {
            entity.health.is_some_and(|health| {
                health.maximum > 0
                    && i128::from(health.current) * 100
                        < i128::from(health.maximum) * i128::from(threshold)
            })
        })
}

fn visible(
    config: &VisualConfig,
    assets: Option<&VisualAssets>,
    entity: &Entity,
    alpha: &[Option<i64>],
) -> bool {
    if entity.blueprint_pending && config.hides_pending_blueprint(entity.template_id) {
        return false;
    }
    if config.definition(entity.template_id).is_some()
        && assets.is_some_and(|assets| assets.has_template(entity.template_id))
    {
        config.alpha(entity) > 0.0
    } else {
        !alpha
            .get(entity.template_id as usize)
            .copied()
            .flatten()
            .is_some_and(|value| value <= 0)
    }
}

struct EmitterOrigin {
    base: [f32; 3],
    handle: Handle,
    facing: u16,
    turret_facing: Option<u16>,
}

pub(super) fn on_beam(
    effects: &mut Vec<Effect>,
    budget: usize,
    config: &VisualConfig,
    cue: &engine_render_proto::fx::Cue,
    effect: &Effect,
) -> usize {
    use engine_render_proto::fx::CueKind;
    let Shape::StyledBeam { from, to, .. } = effect.shape else {
        return 0;
    };
    let (source, template) = match cue.kind {
        CueKind::WeaponFired {
            source,
            source_template,
            ..
        }
        | CueKind::Assisted {
            source,
            source_template,
            ..
        } => (source, source_template),
        _ => return 0,
    };
    let Some(name) = config.beam_name(&cue.kind) else {
        return 0;
    };
    let mut dropped = 0;
    for (i, style) in config.emitters(template).iter().enumerate() {
        if style.beam() != Some(name) {
            continue;
        }
        let seed =
            engine_math::mix_u64(source.0 ^ effect.frame.rotate_left(19) ^ u64::from(cue.sequence));
        if seed % 100 >= u64::from(style.chance) {
            continue;
        }
        let aimed = style.mode == EmitterMode::Aim;
        let at = EmitterOrigin {
            handle: source,
            base: if aimed { from } else { to },
            facing: 0,
            turret_facing: None,
        };
        let available = budget.saturating_sub(effects.len());
        dropped += emit(
            effects,
            at,
            style,
            aimed.then_some(to),
            effect.frame,
            available,
            i as u8,
        );
    }
    dropped
}

fn deaths(
    effects: &mut Vec<Effect>,
    budget: usize,
    config: &VisualConfig,
    cues: &[engine_render_proto::fx::Cue],
    now: u64,
) -> usize {
    let mut dropped = 0;
    for cue in cues {
        let engine_render_proto::fx::CueKind::EntityDestroyed {
            entity,
            template,
            warhead: Some(hit),
            pose: Some(pose),
            ..
        } = cue.kind
        else {
            continue;
        };
        if cue.frame > now {
            continue;
        }
        for (index, style) in config.emitters(template).iter().enumerate() {
            let Some(delay) = style.death_delay(hit) else {
                continue;
            };
            let start = cue.frame.saturating_add(u64::from(delay));
            if start.saturating_add(
                u64::from(style.lifetime_max)
                    + u64::from(
                        style
                            .motion
                            .as_ref()
                            .and_then(|m| m.tail)
                            .map_or(0, |(_, r)| r[1]),
                    ),
            ) <= now
            {
                continue;
            }
            if engine_math::mix_u64(entity.0 ^ start.rotate_left(19) ^ u64::from(cue.sequence))
                % 100
                >= u64::from(style.chance)
            {
                continue;
            }
            let at = EmitterOrigin {
                base: super::world(pose.position),
                handle: entity,
                facing: 0,
                turret_facing: None,
            };
            let allowance = budget.saturating_sub(effects.len());
            dropped += emit(effects, at, style, None, start, allowance, index as u8);
        }
    }
    dropped
}

/// One perpendicular basis per span. A vertical segment has no preferred azimuth.
fn span_basis([x, y, z]: [f32; 3], length: f32) -> ([f32; 3], [f32; 3]) {
    let len = x.hypot(y);
    if len <= f32::EPSILON {
        return ([1., 0., 0.], [0., z.signum(), 0.]);
    }
    let (dx, dy) = (x / len, y / len);
    (
        [-dy, dx, 0.],
        [-dx * z / length, -dy * z / length, len / length],
    )
}

fn emit(
    effect: &mut Vec<Effect>,
    entity: EmitterOrigin,
    style: &EmitterStyle,
    target: Option<[f32; 3]>,
    frame: u64,
    allowance: usize,
    emitter: u8,
) -> usize {
    let base = entity.base;
    let angle = match style.offset_facing {
        OffsetFacing::World => 0.0,
        OffsetFacing::Body => f32::from(entity.facing) * std::f32::consts::TAU / 65536.0,
        OffsetFacing::Turret => {
            f32::from(entity.turret_facing.unwrap_or(entity.facing)) * std::f32::consts::TAU
                / 65536.0
        }
        OffsetFacing::Target => target.map_or(0.0, |target| {
            (target[1] - base[1]).atan2(target[0] - base[0])
        }),
    };
    let (sin, cos) = angle.sin_cos();
    let [forward, right, height] = style.offset.map(|value| f32::from(value) / 256.0);
    let origin = [
        base[0] + forward * cos - right * sin,
        base[1] + forward * sin + right * cos,
        base[2] + height,
    ];
    let delta = target.map_or([0.0; 3], |target| {
        std::array::from_fn(|axis| target[axis] - origin[axis])
    });
    let distance = delta.iter().map(|v| v * v).sum::<f32>().sqrt();
    let velocity: [f32; 3] = std::array::from_fn(|axis| {
        f32::from(style.velocity[axis]) / 256.0
            + if distance > 0.0 {
                delta[axis] / distance * f32::from(style.speed) / 256.0
            } else {
                0.0
            }
    });
    let [start, end] = style.along.map(|v| f32::from(v) / 1000.);
    let seed = engine_math::mix_u64(
        entity.handle.0 ^ frame.rotate_left(21) ^ u64::from(emitter).rotate_left(45),
    );
    let requested = if let Some(span) = style.span {
        (distance * 256. * (end - start) / f32::from(span.spacing)).floor() as usize
    } else {
        usize::from(style.min_count + (seed % u64::from(style.count - style.min_count + 1)) as u8)
    };
    let count = requested.min(allowance);
    let normal = style.span.map(|_| span_basis(delta, distance));
    for index in 0..count {
        let fraction = if style.span.is_some() {
            index as f32 / requested as f32
        } else if requested == 1 {
            0.5
        } else {
            index as f32 / (requested - 1) as f32
        };
        let along = start + (end - start) * fraction;
        let mut origin = if style.mode == EmitterMode::Aim {
            std::array::from_fn(|axis| origin[axis] + delta[axis] * along)
        } else {
            origin
        };
        let mut velocity = velocity;
        if let (Some(span), Some((u, v))) = (style.span, normal) {
            let (s, c) = (along * distance * 256. * f32::from(span.twist) / 1000.).sin_cos();
            let mut h = engine_math::mix_u64(seed ^ (index as u64).rotate_left(52));
            let mut jitter = || {
                h = engine_math::mix_u64(h);
                f32::from(h as u16) / 65535. - 0.5
            };
            let mut drift = [0.; 3];
            for i in 0..3 {
                let radial = u[i] * c + v[i] * s;
                origin[i] +=
                    (radial * f32::from(span.radius) + jitter() * f32::from(span.spread)) / 256.;
                drift[i] = radial + jitter() * f32::from(span.heading_scatter) / 1000.;
            }
            let speed =
                (f32::from(span.out_speed) + jitter() * f32::from(span.out_scatter)) / 25600.;
            let inv = speed / drift[0].hypot(drift[1]).hypot(drift[2]).max(f32::EPSILON);
            for i in 0..3 {
                velocity[i] += inv * drift[i];
            }
        }
        let lifetime = u64::from(style.lifetime)
            + if style.lifetime_max == style.lifetime {
                0
            } else {
                engine_math::mix_u64(seed ^ (index as u64).rotate_left(52))
                    % u64::from(style.lifetime_max - style.lifetime + 1)
            };
        let motion = style.motion.as_ref().map(|spec| {
            super::particles::State::spawn(
                spec,
                (entity.handle, emitter),
                frame,
                index,
                &mut origin,
                &mut velocity,
                lifetime,
            )
        });
        let duration = motion.as_ref().map_or(lifetime, |s| s.duration());
        effect.push(Effect {
            shape: Shape::Particle {
                origin,
                velocity,
                motion,
            },
            color: style.color.map(|value| f32::from(value) / 255.0),
            frame,
            duration,
        });
    }
    requested - count
}

impl Emitters {
    pub fn begin_observation(&mut self) {
        self.poses.clear();
    }

    pub fn record_pose(&mut self, entity: &Entity) {
        self.poses
            .push((entity.handle, entity.facing, entity.turret_facing));
    }

    pub fn compatible(previous: &Self, current: Option<&VisualConfig>) -> Self {
        let mut result = Self {
            last_frame: previous.last_frame,
            ..Default::default()
        };
        if let Some(config) = current {
            for (&(handle, _), active) in &previous.active {
                if let Some(index) = config
                    .periodic_emitters(active.template)
                    .iter()
                    .position(|style| *style == active.style)
                {
                    result.active.insert((handle, index as u8), active.clone());
                }
            }
        }
        result
    }

    pub fn update(
        &mut self,
        observation: Observation<'_>,
        effects: &mut Vec<Effect>,
        budget: usize,
    ) -> usize {
        let Observation {
            frame,
            cues,
            config,
            assets,
            host,
            terrain,
            alpha,
        } = observation;
        if self.last_frame == Some(frame.frame) {
            return 0;
        }
        if self.last_frame.is_some_and(|last| last > frame.frame) {
            self.active.clear();
        }
        self.last_frame = Some(frame.frame);
        let Some(config) = config else {
            self.active.clear();
            return 0;
        };
        let mut dropped = deaths(effects, budget, config, cues, frame.frame);
        if !config.has_emitters() {
            self.active.clear();
            return dropped;
        }
        self.poses.sort_unstable_by_key(|(handle, _, _)| *handle);
        let needs_targets = !frame.aim_intents.is_empty()
            && frame.entities.iter().any(|entity| {
                config
                    .periodic_emitters(entity.template_id)
                    .iter()
                    .any(|style| style.mode == EmitterMode::Aim)
            });
        let visible_entities: BTreeMap<_, _> = frame
            .entities
            .iter()
            .filter(|entity| {
                (needs_targets || !config.periodic_emitters(entity.template_id).is_empty())
                    && visible(config, assets, entity, alpha)
            })
            .map(|entity| (entity.handle, entity))
            .collect();
        let aims: BTreeMap<_, _> = frame
            .aim_intents
            .iter()
            .filter(|_| needs_targets)
            .filter_map(|intent| {
                let target = match intent.target {
                    AimTarget::Entity(handle) => {
                        visible_entities.get(&handle).map(|entity| position(entity))
                    }
                    AimTarget::Cell { x, y } => Some([
                        x as f32 + 0.5,
                        y as f32 + 0.5,
                        terrain.map_or(0.0, |terrain| {
                            f32::from(terrain.height(x, y)) * (13.0 / 32.0)
                        }),
                    ]),
                    AimTarget::Surface { x, y, z, .. } => {
                        Some([x, y, z].map(|value| (value as f64 / Q32) as f32))
                    }
                }?;
                Some((intent.source, target))
            })
            .collect();
        self.active.retain(|(handle, index), active| {
            visible_entities.get(handle).is_some_and(|entity| {
                config
                    .periodic_emitters(entity.template_id)
                    .get(usize::from(*index))
                    .is_some_and(|style| {
                        active.template == entity.template_id
                            && *style == active.style
                            && enabled(style, entity, host)
                            && (style.mode != EmitterMode::Aim || aims.contains_key(handle))
                    })
            })
        });

        // One pass over the bounded pool. No per-emitter search for live children.
        let mut live = BTreeMap::new();
        for effect in &*effects {
            if let Shape::Particle {
                motion: Some(ref state),
                ..
            } = effect.shape
            {
                *live.entry(state.key).or_insert(0usize) += 1;
            }
        }
        for entity in &frame.entities {
            if !visible(config, assets, entity, alpha) {
                continue;
            }
            for (index, style) in config
                .periodic_emitters(entity.template_id)
                .iter()
                .enumerate()
            {
                if !enabled(style, entity, host) {
                    continue;
                }
                let target = match style.mode {
                    EmitterMode::Point => None,
                    EmitterMode::Aim => match aims.get(&entity.handle) {
                        Some(target) => Some(*target),
                        None => continue,
                    },
                };
                let key = (entity.handle, index as u8);
                if !self.active.contains_key(&key) && self.active.len() >= MAX_EMITTERS {
                    dropped += usize::from(style.count);
                    continue;
                }
                let active = self.active.entry(key).or_insert_with(|| Active {
                    template: entity.template_id,
                    style: style.clone(),
                    next: frame.frame,
                    seen: frame.frame,
                });
                if active.template != entity.template_id || active.style != *style {
                    active.template = entity.template_id;
                    active.style = style.clone();
                    active.next = frame.frame;
                }
                active.seen = frame.frame;
                if frame.frame >= active.next {
                    active.next = frame.frame.saturating_add(u64::from(style.period));
                    let seed = engine_math::mix_u64(
                        key.0.0 ^ frame.frame.rotate_left(19) ^ u64::from(key.1).rotate_left(45),
                    );
                    if seed % 100 >= u64::from(style.chance) {
                        continue;
                    }
                    let remaining = usize::from(style.limit)
                        .saturating_sub(live.get(&key).copied().unwrap_or_default());
                    if remaining == 0 {
                        continue;
                    }
                    let allowance = budget.saturating_sub(effects.len());
                    let mut displayed = *entity;
                    if let Ok(index) = self
                        .poses
                        .binary_search_by_key(&entity.handle, |(handle, _, _)| *handle)
                    {
                        displayed.facing = self.poses[index].1;
                        displayed.turret_facing = self.poses[index].2;
                    }
                    dropped += emit(
                        effects,
                        EmitterOrigin {
                            base: position(&displayed),
                            handle: displayed.handle,
                            facing: displayed.facing,
                            turret_facing: displayed.turret_facing,
                        },
                        style,
                        target,
                        frame.frame,
                        allowance.min(remaining),
                        key.1,
                    );
                }
            }
        }
        self.active.retain(|_, active| active.seen == frame.frame);
        dropped
    }
}

#[cfg(test)]
#[path = "emitters_tests.rs"]
mod tests;
