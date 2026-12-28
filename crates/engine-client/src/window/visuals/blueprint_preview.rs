// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Cursor-following translucent building blueprint preview during placement.
use super::SceneVisuals;
use crate::{
    sprite::{SpriteInstance, SpriteScene},
    terrain::TerrainIndex,
    visuals::{Placement, VisualError, VisualPose, VoxelOverrides},
};
use engine_render_proto::{Handle, RenderFramePacket};

const VALID_BLUEPRINT_TINT: [f32; 3] = [1.0, 1.0, 1.0];
const INVALID_BLUEPRINT_TINT: [f32; 3] = [1.0, 0.35, 0.35];

impl SceneVisuals {
    /// Append a translucent, non-pickable ghost sprite at the cursor anchor cell.
    pub fn append_blueprint_preview(
        &mut self,
        sprites: &mut SpriteScene,
        frame: &RenderFramePacket,
        terrain: &TerrainIndex,
        preview: engine_sim::EntityId,
        anchor: (i32, i32),
        valid: bool,
    ) -> Result<bool, VisualError> {
        let target = Handle(preview.to_wire());
        let Some(entity) = frame
            .entities
            .iter()
            .find(|entity| entity.handle == target && entity.blueprint_pending)
        else {
            return Ok(false);
        };
        let Some((config, assets)) = &mut self.assets else {
            return Ok(false);
        };
        let (config, mut assets) = assets.at(config, anchor.0, anchor.1);
        if !assets.has_template(entity.template_id) {
            return Ok(false);
        }
        let style = config.tactical.as_ref();
        let opacity = style.map_or(50, |s| s.preview_opacity);
        if opacity == 0 {
            return Ok(false);
        }
        let elevation = terrain.height(anchor.0, anchor.1);
        let position = [
            anchor.0 as f32 + 0.5,
            anchor.1 as f32 + 0.5,
            f32::from(elevation) * (13.0 / 32.0),
        ];
        let mut ghost = *entity;
        ghost.x = (i64::from(anchor.0) << 32) + (1 << 31);
        ghost.y = (i64::from(anchor.1) << 32) + (1 << 31);
        ghost.z = ((i64::from(elevation) * 13) << 32) / 32;
        ghost.blueprint_pending = false;
        let ramp = terrain.ramp(anchor.0, anchor.1);
        let build = style.filter(|s| s.preview_last_build).and_then(|_| {
            config
                .layers(ghost.template_id)
                .iter()
                .enumerate()
                .filter(|(_, layer)| {
                    layer.state.event == Some(Placement::Blueprint)
                        && layer.state.replace_body
                        && layer.state.playback.hides_on_end()
                })
                .max_by_key(|(_, layer)| layer.state.priority)
        });
        let resolved = if let Some((index, layer)) = build {
            let pose = VisualPose::Idle {
                elapsed_frames: if layer.state.playback.reversed() {
                    0
                } else {
                    layer.visual.idle.duration().saturating_sub(1)
                },
            };
            assets.resolve_layer_on_ramp(config, &ghost, index, pose, ramp)?
        } else {
            assets.resolve_frame_with_voxel(
                config,
                &ghost,
                VisualPose::Idle { elapsed_frames: 0 },
                ramp,
                false,
                VoxelOverrides::default(),
            )?
        };
        sprites.instances.push(SpriteInstance {
            entity: Handle(u64::MAX),
            frame: resolved.frame,
            position,
            opacity: f32::from(opacity) / 100.,
            tint: if valid {
                VALID_BLUEPRINT_TINT
            } else {
                INVALID_BLUEPRINT_TINT
            },
            lighting: [1.0; 4],
            primary: false,
            pickable: false,
            pick_through: true,
            band: Default::default(),
            depth_offset: 0.0,
            color_mask: [0; 3],
            ignore_fog: true,
        });
        Ok(true)
    }
}
