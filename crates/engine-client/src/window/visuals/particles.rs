// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, display-only children. Clips spawned on a trail or landing cannot emit again.
use super::*;
use crate::visuals::ParticleMotion;
use engine_math::mix_u64;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Contact {
    Flying,
    Rebound,
    Landed,
}

/// One display tick, shared by sheet particles and flying fragments. The
/// caller owns the lifetime, the rebounding surface and any child clips.
pub(super) fn integrate(
    position: &mut [f32; 3],
    velocity: &mut [f32; 3],
    gravity: f32,
    elasticity: f32,
    rest_speed: f32,
    floor: impl FnOnce([f32; 3]) -> f32,
) -> Contact {
    velocity[2] -= gravity / 256.;
    for i in 0..3 {
        position[i] += velocity[i];
    }
    if velocity[2] >= 0. {
        return Contact::Flying;
    }
    let ground = floor(*position);
    if position[2] > ground {
        return Contact::Flying;
    }
    position[2] = ground;
    *velocity = velocity.map(|v| v * elasticity);
    velocity[2] = -velocity[2];
    if elasticity == 0. || velocity[0].hypot(velocity[1]).hypot(velocity[2]) * 256. < rest_speed {
        Contact::Landed
    } else {
        Contact::Rebound
    }
}

#[derive(Clone)]
pub(super) struct State {
    pub spec: Arc<ParticleMotion>,
    pub key: (Handle, u8),
    pub previous: [f32; 3],
    ground: f32,
    last: u64,
    bounces: u8,
    seed: u64,
    drift: [i16; 2],
    life: u64,
    tail: u64,
}
impl State {
    pub(super) fn spawn(
        spec: &Arc<ParticleMotion>,
        key: (Handle, u8),
        now: u64,
        index: usize,
        pos: &mut [f32; 3],
        v: &mut [f32; 3],
        life: u64,
    ) -> Self {
        let seed = mix_u64(
            key.0.0
                ^ now.rotate_left(21)
                ^ (index as u64).rotate_left(52)
                ^ u64::from(key.1).rotate_left(45),
        );
        let jitter = |bits: u64, span: u16| {
            ((bits as u16 as f32 / 65535.) * 2. - 1.) * f32::from(span) / 256.
        };
        let ground = pos[2];
        pos[2] += f32::from(spec.above_surface.unwrap_or(spec.lift)) / 256.;
        for (i, axis) in pos[..2].iter_mut().enumerate() {
            *axis += jitter(seed >> (i * 16), spec.radius);
        }
        let seed = mix_u64(seed);
        for (i, speed) in v.iter_mut().enumerate() {
            *speed += jitter(seed >> (i * 16), spec.scatter[i]);
        }
        let tail = spec.tail.map_or(0, |(_, [min, max])| {
            u64::from(min) + mix_u64(seed) % u64::from(max - min + 1)
        });
        Self {
            spec: spec.clone(),
            key,
            previous: *pos,
            ground,
            last: now,
            bounces: spec.bounces,
            seed,
            drift: [0; 2],
            life,
            tail,
        }
    }
    pub(super) fn duration(&self) -> u64 {
        self.life + self.tail
    }
    fn draw_phase(&self, cfg: &VisualConfig, age: u64) -> Option<(usize, u64)> {
        if age >= self.life {
            let (clip, _) = self.spec.tail?;
            let t = age - self.life;
            return (t < self.tail && t < cfg.animations.clips[clip].duration())
                .then_some((clip, t));
        }
        let clip = self.spec.animation?;
        let len = cfg.animations.clips[clip].duration();
        let t = if self.spec.repeat { age % len } else { age };
        (t < len).then_some((clip, t))
    }
    pub(super) fn tint(&self, age: u64) -> Option<[f32; 3]> {
        let colors = &self.spec.colors;
        let end = colors.len().checked_sub(1)?;
        let progress = (age as f32 * f32::from(self.spec.color_rate) / 100.).min(end as f32);
        let left = colors[progress as usize];
        let right = colors[(progress as usize + 1).min(end)];
        Some(std::array::from_fn(|i| {
            let start = f32::from(left[i]);
            (start + (f32::from(right[i]) - start) * progress.fract()) / 255.
        }))
    }
    fn advance(
        &mut self,
        p: &mut [f32; 3],
        v: &mut [f32; 3],
        terrain: Option<&TerrainIndex>,
    ) -> bool {
        self.previous = *p;
        let spec = &self.spec;
        if spec.deceleration > 0 {
            let distance = v[0].hypot(v[1]).hypot(v[2]).max(f32::EPSILON);
            let fraction = (1. - f32::from(spec.deceleration) / (25600. * distance)).max(0.);
            *v = v.map(|speed| speed * fraction);
        }
        for (speed, wind) in v.iter_mut().zip(spec.wind) {
            *speed = *speed * (1. - f32::from(spec.drag) / 1000.) + f32::from(wind) / 256.;
        }
        if let Some([max, interval, odds]) = spec.drift
            && self.last.is_multiple_of(u64::from(interval))
        {
            let draw = mix_u64(self.seed ^ self.last);
            if draw.is_multiple_of(u64::from(odds)) {
                let i = ((draw >> 32) & 1) as usize;
                self.drift[i] = (self.drift[i] + ((draw >> 33) % 3) as i16 - 1)
                    .clamp(-(max as i16), max as i16);
            }
            for (x, d) in p.iter_mut().zip(self.drift) {
                *x += f32::from(d) / 256.;
            }
        }
        if let Some(z) = spec.above_surface {
            for i in 0..2 {
                p[i] += v[i];
            }
            p[2] = terrain
                .and_then(|t| t.ground_height([p[0], p[1]]))
                .unwrap_or(self.ground)
                + f32::from(z) / 256.;
            return true;
        }
        let elasticity = if self.bounces == 0 {
            0.
        } else {
            f32::from(spec.restitution) / 100.
        };
        match integrate(p, v, f32::from(spec.gravity), elasticity, 0., |p| {
            terrain
                .and_then(|t| t.ground_height([p[0], p[1]]))
                .unwrap_or(self.ground)
        }) {
            Contact::Flying => true,
            Contact::Landed => false,
            Contact::Rebound => {
                self.bounces -= 1;
                true
            }
        }
    }
}
pub(super) fn step(
    effects: &mut Vec<Effect>,
    pool: &mut animation_pool::Pool,
    scene: &mut SpriteScene,
    (cfg, assets): (&VisualConfig, &mut VisualAssets),
    packet: &RenderFramePacket,
    terrain: Option<&TerrainIndex>,
) -> Result<usize, VisualError> {
    let now = packet.frame;
    let mut dropped = 0;
    for item in effects.iter_mut() {
        let Shape::Particle {
            origin,
            velocity,
            motion: Some(state),
        } = &mut item.shape
        else {
            continue;
        };
        if now < item.frame {
            continue;
        }
        let age = now - item.frame;
        if age >= item.duration {
            item.duration = 0;
            continue;
        }
        // Lifetimes are checked at admission and before collection. Expired
        // missed ticks never trigger historical sound or emission bursts.
        let mut ended = false;
        while state.last < now {
            state.last += 1;
            ended = !state.advance(origin, velocity, terrain);
            if ended {
                break;
            }
            if state.last == now
                && let Some((clip, period)) = state.spec.child
                && age.is_multiple_of(u64::from(period))
            {
                dropped += pool.emit(clip, now, *origin, state.key.0.0 as u32);
            }
        }
        if ended {
            item.duration = 0;
            if state.last == now
                && let Some(clip) = state.spec.impact
            {
                dropped += pool.emit(clip, now, *origin, state.key.0.0 as u32);
            }
            continue;
        }
        if state.spec.animation.is_none() {
            continue;
        }
        let Some((clip, phase)) = state.draw_phase(cfg, age) else {
            item.duration = 0;
            continue;
        };
        let visual = assets.resolve_animation(cfg, clip, phase)?;
        scene.instances.push(SpriteInstance {
            entity: Handle(u64::MAX),
            frame: visual.frame,
            position: *origin,
            opacity: visual.opacity,
            tint: [1.; 3],
            lighting: [1.; 4],
            primary: false,
            pickable: false,
            pick_through: true,
            band: cfg.animations.clips[clip]
                .visual
                .display_layer
                .unwrap_or(crate::sprite::DisplayBand::Air),
            depth_offset: 0.,
            color_mask: [0; 3],
            ignore_fog: false,
        })
    }
    effects.retain(|item| item.duration > 0);
    Ok(dropped)
}
