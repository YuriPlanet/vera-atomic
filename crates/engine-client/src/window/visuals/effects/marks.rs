// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Delayed ground marks use the same bounded, surface-projected pool as cue marks.
use super::SceneVisuals;
use crate::session::SessionHost;
use engine_map::CellCoord;
use engine_render_proto::{Layer, RenderFramePacket, fog::FogCell};
use std::collections::HashSet;

fn cells((x, y): (i32, i32), width: u8, height: u8) -> impl Iterator<Item = (i32, i32)> {
    (0..i32::from(height)).flat_map(move |dy| {
        (0..i32::from(width)).map(move |dx| (x.saturating_add(dx), y.saturating_add(dy)))
    })
}

fn mark_location(position: [f32; 3]) -> (i32, i32) {
    (position[0].floor() as i32, position[1].floor() as i32)
}

impl SceneVisuals {
    pub(in crate::window::visuals) fn place_clip_marks(
        &mut self,
        frame: &RenderFramePacket,
        host: &SessionHost,
    ) -> usize {
        let Some((config, _)) = self.assets.as_ref() else {
            return 0;
        };
        let requests = &self.animation_pool.stamps;
        if requests.is_empty() {
            return 0;
        }
        // Only index requested cells, once per batch. All entity and resource
        // exclusions come from this observer's packet, including footprints.
        let mut free = HashSet::new();
        for stamp in requests {
            let Some(mark) = &config.animations.clips[stamp.clip].smudge else {
                continue;
            };
            let cells = cells(
                mark_location(stamp.position),
                mark.style.width,
                mark.style.height,
            );
            for (x, y) in cells {
                if frame
                    .fog
                    .as_ref()
                    .is_some_and(|f| f.get(x, y) != FogCell::Visible)
                {
                    continue;
                }
                let Some(tile) = host.map().cell(CellCoord { x, y }) else {
                    continue;
                };
                if tile.blocked || tile.ramp != 0 {
                    continue;
                }
                free.insert((x, y));
            }
        }
        for overlay in self.map_overlays.iter() {
            if !overlay.tiberium && overlay.entity_selected.is_none() {
                free.remove(&(overlay.cell.x, overlay.cell.y));
            }
        }
        for resource in frame.resources.iter().filter(|r| r.amount > 0) {
            free.remove(&(resource.x, resource.y));
        }
        for body in &frame.entities {
            if body.blueprint_pending || body.layer != Layer::Ground {
                continue;
            }
            let Some(def) = host.rules().templates().get(body.template_id as usize) else {
                continue;
            };
            let origin = ((body.x >> 32) as i32, (body.y >> 32) as i32);
            for &(dx, dy) in &def.footprint {
                free.remove(&(origin.0.saturating_add(dx), origin.1.saturating_add(dy)));
            }
        }
        for (&cell, mark) in &self.smudges.cells {
            for pos in cells(cell, mark.style.width, mark.style.height) {
                free.remove(&pos);
            }
        }
        let mut dropped = 0;
        for stamp in requests {
            let Some(mark) = &config.animations.clips[stamp.clip].smudge else {
                continue;
            };
            let at = mark_location(stamp.position);
            let footprint = || cells(at, mark.style.width, mark.style.height);
            if !footprint().all(|(x, y)| {
                free.contains(&(x, y))
                    && host
                        .map()
                        .cell(CellCoord { x, y })
                        .is_some_and(|c| mark.land.contains_code(c.land_type))
            }) {
                continue;
            }
            let Some(tile) = host.map().cell(CellCoord { x: at.0, y: at.1 }) else {
                continue;
            };
            let floor =
                (engine_math::terrain_level_z(tile.height).to_bits() as f64 / crate::Q32) as f32;
            if mark
                .max_height
                .is_some_and(|height| (stamp.position[2] - floor) * 256. >= f32::from(height))
            {
                continue;
            }
            for pos in footprint() {
                free.remove(&pos);
            }
            if !self.smudges.record(
                at,
                (frame.frame, stamp.sequence),
                mark.style,
                None,
                Some(&mark.art),
            ) {
                dropped += 1;
            }
        }
        dropped
    }
}

#[cfg(test)]
impl super::Smudges {
    pub(in crate::window::visuals) fn observe_marks(
        &self,
        audit: &mut crate::visuals::audit::Recorder,
        config: &crate::visuals::VisualConfig,
        requests: &[super::super::animation_pool::ClipStamp],
        now: u64,
        scene: &crate::sprite::SpriteScene,
    ) {
        // A reusable smudge stage may be submitted by a normal death cue
        // or an animation stamp. Credit only the stage that actually appeared.
        for (&cell, mark) in &self.cells {
            if mark.frame != now {
                continue;
            }
            let name = match mark.template {
                Some(template) => config.smudge_bindings[template as usize].as_deref(),
                None => mark.art_name.as_deref(),
            };
            if let Some(name) = name
                && let Some(visible) = Self::submission(mark, cell, scene)
            {
                audit.smudge(config, cell, name, mark.depth, visible);
            }
        }
        for stamp in requests {
            let cell = mark_location(stamp.position);
            let clip = &config.animations.clips[stamp.clip];
            let Some(mark) = self.cells.get(&cell).filter(|mark| {
                mark.frame == now && mark.sequence == stamp.sequence && mark.template.is_none()
            }) else {
                continue;
            };
            audit.ground_mark(
                config,
                &clip.name,
                cell,
                Self::submission(mark, cell, scene),
            );
        }
    }

    fn submission(
        mark: &super::Smudge,
        cell: (i32, i32),
        scene: &crate::sprite::SpriteScene,
    ) -> Option<bool> {
        let image = mark.image.as_ref()?;
        let mut matches = scene.instances.iter().filter(|p| {
            std::sync::Arc::ptr_eq(&p.frame, image)
                && mark_location(p.position) == cell
                && !p.primary
                && !p.pickable
        });
        let sprite = matches.next()?;
        assert!(matches.next().is_none(), "duplicate mark at {cell:?}");
        Some(
            sprite.opacity > 0.
                && image
                    .rgba()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] != 0),
        )
    }

    pub(in crate::window::visuals) fn has_ground_art(
        &self,
        cell: (i32, i32),
        name: &str,
        frame: u64,
        scene: &crate::sprite::SpriteScene,
    ) -> bool {
        self.cells.get(&cell).is_some_and(|s| {
            s.art_name.as_deref() == Some(name)
                && s.frame == frame
                && s.template.is_none()
                && s.depth == 0
                && Self::submission(s, cell, scene) == Some(true)
        })
    }
}
