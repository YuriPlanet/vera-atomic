// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve indexed light masks only from the current authorized display packet.
#[cfg(test)]
mod tests;
use super::{SceneVisuals, Shape, observe, world};
use crate::{
    Camera,
    geometry::{Geometry, LightStamp},
    session::SessionHost,
    visuals::{AlphaMask, LightProjection, VisualAssets},
};
use engine_map::{CellCoord, SurfaceId, SurfaceNode};
use engine_math::SimFixed;
use engine_render_proto::{Layer, RenderFramePacket, fog::FogCell, fx::Point};
use engine_sim::{Position, SurfaceTarget};
use std::collections::BTreeMap;

impl SceneVisuals {
    pub(in crate::window) fn append_light_stamps(
        &self,
        geometry: &mut Geometry<'_>,
        camera: &Camera,
        frame: &RenderFramePacket,
        host: Option<&SessionHost>,
    ) {
        let Some((config, assets)) = &self.assets else {
            return;
        };
        if frame
            .fog
            .as_ref()
            .is_some_and(|view| Some(view.observer) != frame.observer)
        {
            return;
        }
        let min = camera.world([0.; 2]);
        let max = camera.world(camera.size);
        self.impact.stamp(geometry, frame, min, max);
        let visible = |x: i32, y: i32| {
            frame
                .fog
                .as_ref()
                .is_none_or(|fog| fog.get(x, y) == FogCell::Visible)
        };
        for effect in &self.effects {
            let Shape::Particle {
                origin,
                velocity,
                motion: Some(state),
            } = &effect.shape
            else {
                continue;
            };
            let Some(mask) = &state.spec.mask else {
                continue;
            };
            if !visible(origin[0].floor() as i32, origin[1].floor() as i32)
                || !frame
                    .frame
                    .checked_sub(effect.frame)
                    .is_some_and(|age| age < effect.duration)
            {
                continue;
            }
            let heading = (velocity[1].atan2(velocity[0]) * TURNS).round() as i32 as u16;
            if let Some(stamp) = mask_stamp(assets, mask, *origin, [0; 2], heading, [min, max]) {
                geometry.stamp(stamp);
            }
        }
        if config.alpha_images.is_empty() {
            return;
        }
        // One candidate per observed actor and one roof lookup per distinct
        // receiver cell. Only Geometry::stamp spends the draw budget, after
        // the final surface height and camera clip are known. A long row of
        // off-screen projectors must not starve a visible one.
        let mut projected = Vec::new();
        let mut roofs = BTreeMap::<CellCoord, f32>::new();
        for e in &frame.entities {
            let Some(def) = config.alpha_images.get(&e.template_id) else {
                continue;
            };
            if e.blueprint_pending
                || e.layer == Layer::Subterranean
                || self.hidden_entities.contains(&e.handle)
                || self.cloak.suppressed(e.handle)
                || !visible((e.x >> 32) as i32, (e.y >> 32) as i32)
                || def
                    .excluded
                    .is_some_and(|tag| host.is_none() || observe::has_tag(host, e, tag))
                || def.power.is_some_and(|(a, b, below)| {
                    !observe::owner_counter(host, e, a)
                        .zip(observe::owner_counter(host, e, b))
                        .is_some_and(|(x, y)| (x < y) == below)
                })
            {
                continue;
            }
            let facing = if def.turret {
                e.turret_facing.unwrap_or(e.facing)
            } else {
                e.facing
            };
            let facing = facing.wrapping_add(def.facing_offset);
            let [x, y, z] = world(Point {
                x: e.x,
                y: e.y,
                z: e.z,
            });
            if let Some(projection) = def.projection {
                let Some(host) = host else { continue };
                let (point, heading) = endpoint([x, y], facing, frame.frame, projection);
                let cell = point.cell_floor();
                if visible(cell.x, cell.y)
                    && let Some(height) = surface_height(host, point)
                {
                    roofs.entry(cell).or_insert(f32::NEG_INFINITY);
                    projected.push((point, height, heading, def));
                }
            } else if let Some(stamp) =
                mask_stamp(assets, &def.mask, [x, y, z], def.offset, facing, [min, max])
            {
                geometry.stamp(stamp);
            }
        }
        if projected.is_empty() {
            return;
        }
        let Some(host) = host else {
            return;
        };
        for actor in &frame.entities {
            let Some(light) = config.illumination(actor.template_id) else {
                continue;
            };
            let (x, y) = ((actor.x >> 32) as i32, (actor.y >> 32) as i32);
            if light.receiver_height == 0
                || actor.layer != Layer::Ground
                || actor.blueprint_pending
                || !visible(x, y)
                || self.hidden_entities.contains(&actor.handle)
                || self.cloak.suppressed(actor.handle)
            {
                continue;
            }
            let Some(def) = host.rules().templates().get(actor.template_id as usize) else {
                continue;
            };
            let z = (actor.z as f64 / crate::Q32) as f32 + f32::from(light.receiver_height) / 256.;
            let mut lift = |dx, dy| {
                if let Some(height) = roofs.get_mut(&CellCoord {
                    x: x.saturating_add(dx),
                    y: y.saturating_add(dy),
                }) {
                    *height = height.max(z);
                }
            };
            if def.footprint.is_empty() {
                lift(0, 0);
            }
            for &(dx, dy) in &def.footprint {
                lift(dx, dy);
            }
        }
        for (point, floor, heading, def) in projected {
            let z = roofs[&point.cell_floor()].max(floor);
            let pos = world(Point {
                x: point.x.to_bits(),
                y: point.y.to_bits(),
                z: 0,
            });
            if let Some(stamp) = mask_stamp(
                assets,
                &def.mask,
                [pos[0], pos[1], z],
                def.offset,
                heading,
                [min, max],
            ) {
                geometry.stamp(stamp);
            }
        }
    }
}

const TURNS: f32 = 65536. / std::f32::consts::TAU;

/// Symmetric acceleration, cruise and braking, sampled without per-lamp clocks.
fn sweep_angle(frame: u64, [arc, rate, accel]: [f32; 3]) -> f32 {
    let peak = rate.min((arc * accel).sqrt());
    let ramp = peak / accel;
    let span = (arc / peak + ramp).ceil() as u64;
    let phase = frame % (2 * span);
    let t = phase.min(2 * span - phase) as f32;
    let end = arc / peak + ramp;
    let travelled = if t < ramp {
        0.5 * accel * t * t
    } else if t < end - ramp {
        peak * (t - 0.5 * ramp)
    } else {
        arc - 0.5 * accel * (end - t).max(0.).powi(2)
    };
    travelled - arc * 0.5
}

fn endpoint(
    [x, y]: [f32; 2],
    facing: u16,
    frame: u64,
    projection: LightProjection,
) -> (Position, u16) {
    let angle = projection.sweep.map_or(0., |args| sweep_angle(frame, args));
    let heading = facing.wrapping_add((angle * TURNS).round() as i32 as u16);
    let (sin, cos) = (f32::from(heading) / TURNS).sin_cos();
    let distance = f32::from(projection.distance) / 256.;
    let coordinate = |f: f32| SimFixed::from_bits((f64::from(f) * crate::Q32).round() as i64);
    (
        Position {
            x: coordinate(x + cos * distance),
            y: coordinate(y + sin * distance),
        },
        heading,
    )
}

fn surface_height(host: &SessionHost, position: Position) -> Option<f32> {
    let cell = position.cell_floor();
    let base = SurfaceNode {
        cell,
        surface: SurfaceId(0),
    };
    std::iter::once(base)
        .chain(host.map().additional_surface_cells_at(cell).map(|s| s.node))
        .filter_map(|node| {
            host.sim()
                .surface_target_pose(SurfaceTarget { node, position })
                .map(|p| p.z)
        })
        .max()
        .map(|z| (z.to_bits() as f64 / crate::Q32) as f32)
}

fn mask_stamp(
    assets: &VisualAssets,
    source: &AlphaMask,
    [x, y, z]: [f32; 3],
    offset: [i16; 2],
    facing: u16,
    [min, max]: [[f32; 2]; 2],
) -> Option<LightStamp> {
    let center = crate::project(x, y, z);
    let (size, indices) = match source {
        AlphaMask::Indexed { name, .. } => {
            let mask = assets.alpha_masks.get(name)?;
            let direction = (usize::from(facing) * mask.frames.len()) >> 16;
            ([mask.width, mask.height], mask.frames[direction].clone())
        }
        AlphaMask::Spot(size) => radial(*size)?,
    };
    let origin = std::array::from_fn(|i| {
        (center[i].round() as i32)
            .saturating_add(i32::from(offset[i]))
            .saturating_sub(size[i] as i32 / 2)
    });
    if (0..2).any(|i| {
        origin[i] as f32 >= max[i] || origin[i].saturating_add(size[i] as i32) as f32 <= min[i]
    }) {
        return None;
    }
    Some(LightStamp {
        color: [255; 3],
        origin,
        size,
        indices,
    })
}

/// Finite atlas of contact flashes. The factor multiplies the authorized
/// scene before fogging. A black surface stays black under a white pulse.
fn radial(index: u8) -> Option<([u32; 2], std::sync::Arc<[u8]>)> {
    use std::sync::{Arc, OnceLock};
    static BANK: [OnceLock<Arc<[u8]>>; 90] = [const { OnceLock::new() }; 90];
    let slot = BANK.get(usize::from(index))?;
    let r = 2 * i32::from(index) + 1;
    let indices = slot.get_or_init(|| {
        let mut pixels = Vec::with_capacity(((2 * r + 1) * r) as usize);
        for y in -(r / 2)..=(r / 2) {
            for x in -r..=r {
                let d = (x * x + 4 * y * y).isqrt();
                let mask = if d > r {
                    0
                } else {
                    (12 + 4 * ((r - d) / 2)).min(255)
                };
                pixels.push((127 + ((mask * 127 + 128) / 256)) as u8);
            }
        }
        pixels.into()
    });
    Some(([(2 * r + 1) as u32, r as u32], indices.clone()))
}

pub(super) fn pulse(g: &mut Geometry<'_>, [x, y, z]: [f32; 3], index: u8) {
    colored_pulse(g, [x, y, z], index, [255; 3]);
}

pub(super) fn colored_pulse(g: &mut Geometry<'_>, [x, y, z]: [f32; 3], index: u8, color: [u8; 3]) {
    let Some((size, indices)) = radial(index) else {
        return;
    };
    let r = size[0] as i32 / 2;
    let [sx, sy] = crate::project(x, y, z);
    g.stamp(LightStamp {
        color,
        origin: [sx.round() as i32 - r, sy.round() as i32 - r / 2],
        size,
        indices,
    });
}
