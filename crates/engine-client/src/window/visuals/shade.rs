// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sample authorized ground stencils at the receiver footprint. No GPU readback
//! or lazy VXL rasterization. Multiple casts share the strongest coverage.
use crate::{
    sprite::{SpriteInstance, SpriteScene},
    visuals::VisualConfig,
};
use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode};
use engine_render_proto::{Layer, RenderFramePacket};
use std::collections::HashMap;

fn bucket(v: f32) -> i32 {
    (v / 64.).floor() as i32
}

fn coverage(s: &SpriteInstance, point: [f32; 2]) -> f32 {
    let [x, y, z] = s.position;
    let [u, v] = crate::project(x, y, z);
    let left = point[0] - u - s.frame.offset_x as f32;
    let top = point[1] - v - s.frame.offset_y as f32;
    let mut total = 0;
    for dx in [-8., 0., 8.] {
        for dy in [-4., 0., 4.] {
            let x = (left + dx).floor() as i32;
            let y = (top + dy).floor() as i32;
            if (0..s.frame.width as i32).contains(&x) && (0..s.frame.height as i32).contains(&y) {
                total += u32::from(
                    s.frame.rgba()[4 * (x as usize + y as usize * s.frame.width as usize) + 3],
                );
            }
        }
    }
    s.opacity * total as f32 / (9. * 255.)
}
fn entrance(map: &StaticMap, x: f32, y: f32, surface: SurfaceId) -> f32 {
    let cell = CellCoord {
        x: x.floor() as i32,
        y: y.floor() as i32,
    };
    let mut weight = 0f32;
    for dx in -1..=1 {
        for dy in -1..=1 {
            let c = CellCoord {
                x: cell.x + dx,
                y: cell.y + dy,
            };
            let node = SurfaceNode { cell: c, surface };
            if !map.at_portal(node) {
                continue;
            }
            // A recessed mouth already has a visible, covered approach.
            // A direct link starts at the road cell itself: never shade
            // the preceding road or the neighbouring lane.
            let d = (x - c.x as f32 - 0.5).hypot(y - c.y as f32 - 0.5);
            let inset = map
                .surface_links(node)
                .iter()
                .any(|l| l.transit_ticks == 0 && l.to.surface.0 != 0 && map.at_portal(l.to));
            let reach = if inset || surface.0 != 0 { 1. } else { 0.5 };
            let t = ((reach - d) * 2.).clamp(0., 1.);
            weight = weight.max(t * t * (3. - 2. * t));
        }
    }
    weight
}
pub(super) fn apply(
    scene: &mut SpriteScene,
    frame: &RenderFramePacket,
    config: &VisualConfig,
    map: Option<&StaticMap>,
) {
    let [amount, portal] = config.cast_shadows;
    if amount == 0 && portal == 0 {
        return;
    }
    let mut buckets = HashMap::<_, Vec<_>>::new();
    for item in &scene.instances {
        if !item.frame.terrain_darken()
            || !item.frame.darken()
            || item.frame.voxel_request().is_some()
        {
            continue;
        }
        let [x, y, z] = item.position;
        let [u, v] = crate::project(x, y, z);
        let x = u + item.frame.offset_x as f32;
        let y = v + item.frame.offset_y as f32;
        for i in bucket(x - 8.)..=bucket(x + item.frame.width as f32 + 8.) {
            for j in bucket(y - 4.)..=bucket(y + item.frame.height as f32 + 4.) {
                let b = buckets.entry((i, j)).or_default();
                if b.len() < 64 {
                    b.push(item);
                }
            }
        }
    }
    let portals = map.filter(|m| portal != 0 && m.has_timed_links());
    if buckets.is_empty() && portals.is_none() {
        return;
    }
    let mut factors = HashMap::new();
    for e in &frame.entities {
        if e.layer != Layer::Ground
            || e.blueprint_pending
            || !config
                .definition(e.template_id)
                .is_some_and(|v| !v.writes_depth)
        {
            continue;
        }
        let [x, y, z] = [e.x, e.y, e.z].map(|v| (v as f64 / crate::Q32) as f32);
        let p = crate::project(x, y, z);
        let cover = portals.map_or(0., |m| entrance(m, x, y, SurfaceId(e.surface_id)));
        let mut shade = cover * f32::from(portal);
        if e.surface_id == 0
            && let Some(b) = buckets.get(&(bucket(p[0]), bucket(p[1])))
        {
            for s in b {
                if s.entity != e.handle && (z - s.position[2]).abs() <= 13. / 32. {
                    shade = shade.max(coverage(s, p) * f32::from(amount));
                }
            }
        }
        if shade > 0. {
            factors.insert(e.handle, (1. - shade / 100., 1. - cover));
        }
    }
    for s in &mut scene.instances {
        let Some(&(f, sunlight)) = factors.get(&s.entity) else {
            continue;
        };
        if s.frame.darken() {
            // Lose the projected shadow before its receiver switches to the cliff.
            s.opacity *= sunlight;
        } else if s.band == crate::sprite::DisplayBand::Ground && !s.frame.unlit {
            for v in &mut s.tint {
                *v *= f;
            }
        }
    }
}
