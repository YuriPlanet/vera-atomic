// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve independent animation frames through the shared material and LRU cache.
use super::{ResolvedVisual, VisualAssets, error, resolve::Projection};
use crate::visuals::{VisualConfig, VisualError, VisualPose};

impl VisualAssets {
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
        let material = self
            .material_by_animation
            .get(index)
            .and_then(Option::as_ref)
            .filter(|binding| binding.matches(&clip.visual))
            .ok_or_else(|| error(&clip.visual.image, "animation material not loaded"))?
            .id;
        self.resolve_def(
            config,
            None,
            VisualPose::Idle {
                elapsed_frames: elapsed / u64::from(clip.ticks),
            },
            &clip.visual,
            Projection {
                facing: 0,
                material,
                ramp: None,
                overrides: super::VoxelOverrides::default(),
            },
        )
    }
}
