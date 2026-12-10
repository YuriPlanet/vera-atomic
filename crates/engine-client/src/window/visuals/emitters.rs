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

fn emit(
    effect: &mut Vec<Effect>,
    entity: &Entity,
    style: &EmitterStyle,
    target: Option<[f32; 3]>,
    frame: u64,
    allowance: usize,
) -> usize {
    let base = position(entity);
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
    let velocity = std::array::from_fn(|axis| {
        f32::from(style.velocity[axis]) / 256.0
            + if distance > 0.0 {
                delta[axis] / distance * f32::from(style.speed) / 256.0
            } else {
                0.0
            }
    });
    let count = usize::from(style.count).min(allowance);
    for index in 0..count {
        let fraction = if style.count == 1 {
            0.5
        } else {
            index as f32 / f32::from(style.count - 1)
        };
        let along = (f32::from(style.along[0])
            + f32::from(style.along[1] - style.along[0]) * fraction)
            / 1000.0;
        let origin = if style.mode == EmitterMode::Aim {
            std::array::from_fn(|axis| origin[axis] + delta[axis] * along)
        } else {
            origin
        };
        effect.push(Effect {
            shape: Shape::Particle { origin, velocity },
            color: style.color.map(|value| f32::from(value) / 255.0),
            frame,
            duration: u64::from(style.lifetime),
        });
    }
    usize::from(style.count) - count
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
                    .emitters(active.template)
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
        if !config.has_emitters() {
            self.active.clear();
            return 0;
        }
        self.poses.sort_unstable_by_key(|(handle, _, _)| *handle);
        let needs_targets = !frame.aim_intents.is_empty()
            && frame.entities.iter().any(|entity| {
                config
                    .emitters(entity.template_id)
                    .iter()
                    .any(|style| style.mode == EmitterMode::Aim)
            });
        let visible_entities: BTreeMap<_, _> = frame
            .entities
            .iter()
            .filter(|entity| {
                (needs_targets || !config.emitters(entity.template_id).is_empty())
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
                }?;
                Some((intent.source, target))
            })
            .collect();
        self.active.retain(|(handle, index), active| {
            visible_entities.get(handle).is_some_and(|entity| {
                config
                    .emitters(entity.template_id)
                    .get(usize::from(*index))
                    .is_some_and(|style| {
                        active.template == entity.template_id
                            && *style == active.style
                            && enabled(style, entity, host)
                            && (style.mode != EmitterMode::Aim || aims.contains_key(handle))
                    })
            })
        });
        let mut dropped = 0;
        for entity in &frame.entities {
            if !visible(config, assets, entity, alpha) {
                continue;
            }
            for (index, style) in config.emitters(entity.template_id).iter().enumerate() {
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
                    let allowance = budget.saturating_sub(effects.len());
                    let mut displayed = *entity;
                    if let Ok(index) = self
                        .poses
                        .binary_search_by_key(&entity.handle, |(handle, _, _)| *handle)
                    {
                        displayed.facing = self.poses[index].1;
                        displayed.turret_facing = self.poses[index].2;
                    }
                    dropped += emit(effects, &displayed, style, target, frame.frame, allowance);
                    active.next = frame.frame.saturating_add(u64::from(style.period));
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
