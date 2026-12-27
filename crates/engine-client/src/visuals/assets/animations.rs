// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve independent animation frames through the shared material and LRU cache.
use super::{ResolvedVisual, VisualAssets, error, resolve::Projection};
use crate::visuals::{VisualConfig, VisualError, VisualPose};

impl VisualAssets {
    #[cfg(feature = "window")]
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
                self.bindings.material_by_template.get(id as usize),
            ),
            FragmentVoxel::Asset(id) => (
                config.resource_art.get(id),
                self.bindings.material_by_resource.get(id),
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
            .bindings
            .material_by_animation
            .get(index)
            .and_then(Option::as_ref)
            .filter(|binding| {
                let material = &self.materials[binding.id as usize];
                binding.matches(&clip.visual)
                    && (material.primary_palette.is_none()
                        || clip
                            .palette_fallback
                            .as_ref()
                            .is_some_and(|name| name.eq_ignore_ascii_case(&material.palette)))
            })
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
        resolved.opacity *= clip.opacity_at(stage);
        Ok(resolved)
    }
}
