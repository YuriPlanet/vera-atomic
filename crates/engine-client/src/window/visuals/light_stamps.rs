// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve indexed light masks only from the current authorized display packet.
#[cfg(test)]
mod tests;
use super::{SceneVisuals, observe, world};
use crate::{
    Camera,
    geometry::{Geometry, LightStamp},
    session::SessionHost,
};
use engine_render_proto::{Layer, RenderFramePacket, fog::FogCell, fx::Point};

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
        if config.alpha_images.is_empty()
            || frame
                .fog
                .as_ref()
                .is_some_and(|view| Some(view.observer) != frame.observer)
        {
            return;
        }
        let min = camera.world([0.; 2]);
        let max = camera.world(camera.size);
        for e in &frame.entities {
            let Some(def) = config.alpha_images.get(&e.template_id) else {
                continue;
            };
            if e.blueprint_pending
                || e.layer == Layer::Subterranean
                || self.hidden_entities.contains(&e.handle)
                || self.cloak.suppressed(e.handle)
                || frame.fog.as_ref().is_some_and(|fog| {
                    fog.get((e.x >> 32) as i32, (e.y >> 32) as i32) != FogCell::Visible
                })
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
            let Some(mask) = assets.alpha_masks.get(&def.image) else {
                continue;
            };
            let [x, y, z] = world(Point {
                x: e.x,
                y: e.y,
                z: e.z,
            });
            let center = crate::project(x, y, z);
            let size = [mask.width, mask.height];
            let origin: [i32; 2] = std::array::from_fn(|i| {
                center[i].round() as i32 + i32::from(def.offset[i]) - size[i] as i32 / 2
            });
            if (0..2).any(|i| {
                origin[i] as f32 >= max[i] || (origin[i] + size[i] as i32) as f32 <= min[i]
            }) {
                continue;
            }
            let direction =
                (usize::from(e.facing.wrapping_add(def.facing_offset)) * mask.frames.len()) >> 16;
            geometry.stamp(LightStamp {
                origin,
                size,
                indices: mask.frames[direction].clone(),
            });
        }
    }
}
