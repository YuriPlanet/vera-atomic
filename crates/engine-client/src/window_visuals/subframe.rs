// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only samples for body and body-attached visual layers.
use super::SceneVisuals;
use engine_client::presentation::timing::short_arc;
use engine_client::{
    sprite::SpriteScene,
    visuals::{VisualError, VisualPose},
};
use engine_render_proto::{Entity, RenderFramePacket};

pub(super) struct Sample {
    pub index: usize,
    pub entity: Entity,
    pub previous: u16,
    pub pose: VisualPose,
    pub layer: Option<usize>,
    pub turret: bool,
    pub shadow: bool,
}

impl SceneVisuals {
    /// Re-select fallback marker frames from the interpolated display packet.
    pub fn interpolate_markers(&mut self, sprites: &mut SpriteScene, frame: &RenderFramePacket) {
        for &(sprite_index, entity_index) in &self.marker_samples {
            if let (Some(sprite), Some(entity)) = (
                sprites.instances.get_mut(sprite_index),
                frame.entities.get(entity_index),
            ) {
                sprite.frame = self.markers.frame(entity.facing, entity.house);
            }
        }
    }

    /// Reuses the asset cache; does not mutate simulation observations or turret aim.
    pub fn interpolate_facing(
        &mut self,
        sprites: &mut SpriteScene,
        alpha: f32,
    ) -> Result<(), VisualError> {
        let Some((config, assets)) = &mut self.assets else {
            return Ok(());
        };
        for sample in &self.body_samples {
            let mut entity = sample.entity;
            if sample.turret {
                if let Some(facing) = entity.turret_facing {
                    entity.turret_facing = Some(short_arc(sample.previous, facing, alpha));
                }
            } else {
                entity.facing = short_arc(sample.previous, entity.facing, alpha);
            }
            let resolved = if let Some(layer) = sample.layer {
                assets.resolve_layer(config, &entity, layer, sample.pose)?
            } else {
                assets.resolve_frame(config, &entity, sample.pose)?
            };
            if sample.shadow {
                if let Some(shadow) = resolved.shadow {
                    sprites.instances[sample.index].frame = shadow;
                }
            } else {
                sprites.instances[sample.index].frame = resolved.frame;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::short_arc;
    #[test]
    fn interpolates_both_ways_across_wrap_without_turning_the_long_way() {
        assert_eq!(short_arc(65_000, 536, 0.0), 65_000);
        assert_eq!(short_arc(65_000, 536, 0.5), 0);
        assert_eq!(short_arc(65_000, 536, 1.0), 536);
        assert_eq!(short_arc(536, 65_000, 0.5), 0);
    }
}
