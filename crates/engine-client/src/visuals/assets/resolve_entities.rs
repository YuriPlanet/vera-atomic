// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve entity and attachment visual bindings.
use super::{ResolvedVisual, VisualAssets, VoxelOverrides, error, resolve::Projection};
use crate::visuals::{VisualConfig, VisualError, VisualPose};
use engine_render_proto::Entity;

impl VisualAssets {
    /// Resolve the current authored pose; output shares cached sprite pixels.
    pub fn resolve_frame(
        &mut self,
        config: &VisualConfig,
        entity: &Entity,
        pose: VisualPose,
    ) -> Result<ResolvedVisual, VisualError> {
        self.resolve_frame_on_ramp(config, entity, pose, None)
    }

    pub fn resolve_frame_on_ramp(
        &mut self,
        config: &VisualConfig,
        entity: &Entity,
        pose: VisualPose,
        ramp: Option<u8>,
    ) -> Result<ResolvedVisual, VisualError> {
        self.resolve_frame_variant_on_ramp(config, entity, pose, ramp, false)
    }

    /// Select a loaded alternate only when its observed presentation condition holds.
    pub fn resolve_frame_variant_on_ramp(
        &mut self,
        config: &VisualConfig,
        entity: &Entity,
        pose: VisualPose,
        ramp: Option<u8>,
        alternate: bool,
    ) -> Result<ResolvedVisual, VisualError> {
        self.resolve_frame_with_voxel(
            config,
            entity,
            pose,
            ramp,
            alternate,
            VoxelOverrides::default(),
        )
    }

    pub fn resolve_frame_with_voxel(
        &mut self,
        config: &VisualConfig,
        entity: &Entity,
        pose: VisualPose,
        ramp: Option<u8>,
        alternate: bool,
        overrides: VoxelOverrides,
    ) -> Result<ResolvedVisual, VisualError> {
        let def = config.definition(entity.template_id).ok_or_else(|| {
            error(
                "visual",
                format!("no visual definition for template {}", entity.template_id),
            )
        })?;
        let selected = alternate
            .then(|| {
                self.bindings
                    .material_by_alternate
                    .get(entity.template_id as usize)
                    .and_then(Option::as_ref)
            })
            .flatten();
        let def = if selected.is_some() {
            config
                .alternate_defs
                .get(entity.template_id as usize)
                .and_then(Option::as_ref)
                .ok_or_else(|| error(&def.image, "alternate definition was not loaded"))?
        } else {
            def
        };
        let material = selected
            .or_else(|| {
                self.bindings
                    .material_by_template
                    .get(entity.template_id as usize)
                    .and_then(Option::as_ref)
            })
            .ok_or_else(|| error(&def.image, "visual definition was not loaded"))?;
        if !material.matches(def) {
            return Err(error(
                &def.image,
                "visual configuration differs from loaded assets",
            ));
        }
        let material = material.id;
        self.resolve_def(
            config,
            Some(entity),
            pose,
            def,
            Projection {
                facing: entity.facing,
                material,
                ramp,
                overrides,
            },
        )
    }

    /// Resolve one attached part with the same bounded caches as its primary image.
    pub fn resolve_layer(
        &mut self,
        config: &VisualConfig,
        entity: &Entity,
        index: usize,
        pose: VisualPose,
    ) -> Result<ResolvedVisual, VisualError> {
        self.resolve_layer_on_ramp(config, entity, index, pose, None)
    }

    pub fn resolve_layer_on_ramp(
        &mut self,
        config: &VisualConfig,
        entity: &Entity,
        index: usize,
        pose: VisualPose,
        ramp: Option<u8>,
    ) -> Result<ResolvedVisual, VisualError> {
        self.resolve_layer_with_voxel(config, entity, index, pose, ramp, VoxelOverrides::default())
    }

    pub fn resolve_layer_with_voxel(
        &mut self,
        config: &VisualConfig,
        entity: &Entity,
        index: usize,
        pose: VisualPose,
        ramp: Option<u8>,
        overrides: VoxelOverrides,
    ) -> Result<ResolvedVisual, VisualError> {
        let layer = config
            .layers(entity.template_id)
            .get(index)
            .ok_or_else(|| error("visual", "unknown layer"))?;
        if layer.visual.depth_mode.alignment().is_some() {
            let primary = self
                .bindings
                .material_by_template
                .get(entity.template_id as usize)
                .and_then(Option::as_ref);
            if !config
                .definition(entity.template_id)
                .zip(primary)
                .is_some_and(|(def, binding)| {
                    binding.matches(def) && self.materials[binding.id as usize].matches_shape(def)
                })
            {
                return Err(error(
                    &layer.visual.image,
                    "primary Building depth differs from loaded assets",
                ));
            }
        }
        let facing = if layer.turret_facing {
            entity.turret_facing.unwrap_or(entity.facing)
        } else {
            entity.facing
        };
        let material = self
            .bindings
            .material_by_layer
            .get(entity.template_id as usize)
            .and_then(|layers| layers.get(index))
            .and_then(Option::as_ref)
            .ok_or_else(|| error(&layer.visual.image, "visual layer was not loaded"))?;
        if !material.matches(&layer.visual) {
            return Err(error(
                &layer.visual.image,
                "visual configuration differs from loaded assets",
            ));
        }
        let material = material.id;
        self.resolve_def(
            config,
            Some(entity),
            pose,
            &layer.visual,
            Projection {
                facing,
                material,
                ramp,
                overrides,
            },
        )
    }
}
