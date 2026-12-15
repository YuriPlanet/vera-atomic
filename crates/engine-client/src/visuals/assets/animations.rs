// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve independent animation frames through the shared material and LRU cache.
use super::{ResolvedVisual, VisualAssets, error, resolve::Projection};
use crate::visuals::{VisualConfig, VisualError, VisualPose};

impl VisualAssets {
    pub(crate) fn resolve_fragment(
        &mut self,
        config: &VisualConfig,
        source: crate::visuals::FragmentVoxel,
        elapsed_frames: u64,
        facing: u16,
        overrides: super::VoxelOverrides,
    ) -> Result<ResolvedVisual, VisualError> {
        use crate::visuals::FragmentVoxel;
        let (def, material) = match source {
            FragmentVoxel::Visual(id) => (
                config.definition(id),
                self.material_by_template.get(id as usize),
            ),
            FragmentVoxel::Asset(id) => (
                config.resource_art.get(id),
                self.material_by_resource.get(id),
            ),
        };
        let def = def.ok_or_else(|| error("fragment", "unknown fragment asset"))?;
        let material = material
            .and_then(Option::as_ref)
            .filter(|binding| binding.matches(def))
            .ok_or_else(|| error(&def.image, "fragment material not loaded"))?
            .id;
        self.resolve_def(
            config,
            None,
            VisualPose::Idle { elapsed_frames },
            def,
            Projection {
                facing,
                material,
                ramp: None,
                overrides,
            },
        )
    }

    pub(crate) fn resolve_animation(
        &mut self,
        config: &VisualConfig,
        index: usize,
        elapsed: u64,
    ) -> Result<ResolvedVisual, VisualError> {
        let clip = config
            .animations
            .clips
            .get(index)
            .ok_or_else(|| error("animation", "unknown animation"))?;
        self.animation_frame(config, index, clip.stage(elapsed))
    }
    pub(crate) fn animation_frame(
        &mut self,
        config: &VisualConfig,
        index: usize,
        stage: u64,
    ) -> Result<ResolvedVisual, VisualError> {
        let clip = &config.animations.clips[index];
        let material = self
            .material_by_animation
            .get(index)
            .and_then(Option::as_ref)
            .filter(|binding| binding.matches(&clip.visual))
            .ok_or_else(|| error(&clip.visual.image, "animation material not loaded"))?
            .id;
        let mut resolved = self.resolve_def(
            config,
            None,
            VisualPose::Idle {
                elapsed_frames: stage,
            },
            &clip.visual,
            Projection {
                facing: 0,
                material,
                ramp: None,
                overrides: super::VoxelOverrides::default(),
            },
        )?;
        resolved.opacity *= opacity(
            clip.opacity,
            clip.opacity_steps,
            stage,
            u64::from(clip.visual.idle.frames),
        );
        Ok(resolved)
    }
}

fn opacity(base: u8, steps: bool, stage: u64, frames: u64) -> f32 {
    let fade = if steps {
        let progress = stage * 5;
        if progress >= frames * 3 {
            0.25
        } else if progress > frames * 2 {
            0.5
        } else if progress > frames {
            0.75
        } else {
            1.0
        }
    } else {
        1.0
    };
    f32::from(base) / 100.0 * fade
}

#[test]
fn stepped_fade_boundaries_and_constant_alpha() {
    assert_eq!(
        (
            opacity(100, true, 0, 13),
            opacity(100, true, 3, 13),
            opacity(100, true, 6, 13),
            opacity(100, true, 8, 13)
        ),
        (1.0, 0.75, 0.5, 0.25)
    );
    assert_eq!(opacity(75, false, 8, 13), 0.75);
    assert_eq!(opacity(100, true, 11, 20), 0.50);
    assert_eq!(opacity(100, true, 12, 20), 0.25);
}
