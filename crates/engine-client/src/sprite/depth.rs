// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared world sprite depth and per-entity bottom references.
use super::{SpriteInstance, SpriteScene};
use engine_render_proto::Handle;
use std::collections::{HashMap, HashSet};

/// One closer depth unit per three screen rows, seeded from the sprite bottom.
pub(crate) fn vertical(row: f32, bottom: f32) -> f32 {
    bottom - ((bottom - row) / 3.0).floor()
}

/// Building attachments use the bottom-seeded +1 Z walk *down* the
/// blit. World depth increases toward the camera, reversing the native sign.
pub(crate) fn mounted(row: f32, bottom: f32) -> f32 {
    bottom + ((bottom - row) / 3.0).floor()
}

pub(crate) fn bottom(item: &SpriteInstance) -> f32 {
    item.frame.offset_y as f32 + item.frame.height as f32 - 1.0
}

/// Only moving assemblies share a bottom and a painter key. Overlays on
/// depth-writing scenery use their own frame bounds and sort adjustment.
pub(crate) struct References(HashMap<Handle, (f32, [f32; 3], f32)>);
impl References {
    pub(crate) fn new(scene: &SpriteScene) -> Self {
        // Most scenes have only primary sprites. Avoid allocating an entry per
        // entity unless it actually has independently anchored artwork.
        let attached: HashSet<_> = scene
            .instances
            .iter()
            .filter(|item| {
                !item.primary
                    && !item.frame.independent_depth
                    && item.entity.0 != u64::MAX
                    && !item.frame.darken()
            })
            .map(|item| item.entity)
            .collect();
        let mut primary = HashMap::new();
        if attached.is_empty() {
            return Self(primary);
        }
        for item in &scene.instances {
            if item.primary && !item.frame.writes_depth() && attached.contains(&item.entity) {
                let y = crate::project(item.position[0], item.position[1], item.position[2])[1];
                let world_bottom = y + bottom(item);
                primary.entry(item.entity).or_insert((
                    world_bottom,
                    item.position,
                    item.frame.sort_adjust(),
                ));
            }
        }
        Self(primary)
    }
    pub(crate) fn bottom(&self, item: &SpriteInstance) -> f32 {
        if item.frame.independent_depth {
            return bottom(item);
        }
        self.0.get(&item.entity).map_or_else(
            || bottom(item),
            |&(world_bottom, _, _)| {
                world_bottom
                    - crate::project(item.position[0], item.position[1], item.position[2])[1]
            },
        )
    }
    pub(crate) fn sort_key(&self, item: &SpriteInstance, mode: super::DepthMode) -> f32 {
        if item.frame.independent_depth {
            return mode.at(item.position) + item.frame.sort_adjust();
        }
        self.0.get(&item.entity).map_or_else(
            || mode.at(item.position) + item.frame.sort_adjust(),
            |(_, position, adjust)| mode.at(*position) + *adjust,
        )
    }
}
pub(crate) fn correction(item: &SpriteInstance, row: usize, reference: f32) -> f32 {
    if !item.frame.vertical_depth() {
        return 0.0;
    }
    let y = item.frame.offset_y as f32 + row as f32;
    vertical(y, reference) - vertical(y, bottom(item))
}

/// Conservative range of the shared-bottom correction; the floor difference
/// repeats every three source rows, so sampling three rows covers all phases.
pub(crate) fn correction_range(item: &SpriteInstance, reference: f32) -> [f32; 2] {
    let mut range = [0.0_f32; 2];
    for row in 0..item.frame.height.min(3) as usize {
        let delta = correction(item, row, reference);
        range[0] = range[0].min(delta);
        range[1] = range[1].max(delta);
    }
    range
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vertical_gradient_is_bottom_seeded_in_three_row_steps() {
        assert_eq!(
            (0..7).map(|y| vertical(y as f32, 6.0)).collect::<Vec<_>>(),
            vec![4.0, 5.0, 5.0, 5.0, 6.0, 6.0, 6.0]
        );
    }

    #[test]
    fn flat_primary_still_supplies_the_real_bottom_to_vertical_parts() {
        use crate::sprite::SpriteFrame;
        use std::sync::Arc;
        let make = |offset_y, height, primary, vertical| SpriteInstance {
            entity: Handle(42),
            frame: Arc::new(
                SpriteFrame::new(
                    1,
                    height,
                    0,
                    offset_y,
                    vec![255; height as usize * 4],
                    vec![0.0; height as usize],
                )
                .with_world_depth(vertical, false),
            ),
            position: [0.0; 3],
            opacity: 1.0,
            tint: [1.0; 3],
            lighting: [1.0; 4],
            primary,
            pickable: true,
            pick_through: false,
            band: Default::default(),
            depth_offset: 0.0,
            color_mask: [0; 3],
            ignore_fog: false,
        };
        let scene = SpriteScene {
            instances: vec![make(10, 7, true, false), make(-9, 3, false, true)],
        };
        let references = References::new(&scene);
        assert_eq!(references.bottom(&scene.instances[1]), 16.0);
        assert_eq!(correction(&scene.instances[1], 0, 16.0), 15.0);
        let range = correction_range(&scene.instances[1], 16.0);
        assert!((0..3).all(|row| {
            let value = correction(&scene.instances[1], row, 16.0);
            (range[0]..=range[1]).contains(&value)
        }));
    }
}
