// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only samples for body and body-attached visual layers.
use super::SceneVisuals;
use crate::presentation::timing::short_arc;
use crate::{
    sprite::SpriteScene,
    visuals::{VisualError, VisualPose},
};
use engine_render_proto::{Entity, Handle, RenderFramePacket};
use std::collections::HashSet;

pub(super) struct AirShadow {
    pub index: usize,
    pub entity_index: usize,
    pub cell: (i32, i32),
    pub projectile: bool,
}

pub(super) struct Sample {
    pub index: usize,
    pub entity: Entity,
    pub previous: u16,
    pub previous_body: Option<u16>,
    pub ground_pose: Option<([i16; 2], [i16; 2])>,
    pub rock: Option<([i16; 2], [i16; 2])>,
    pub pose: VisualPose,
    pub layer: Option<usize>,
    pub turret: bool,
    pub shadow_index: Option<usize>,
    pub height_above_ground: Option<u32>,
    pub ramp: Option<u8>,
    pub alternate: bool,
}

impl SceneVisuals {
    /// Re-anchor airborne shadows to the receiver under the interpolated XY.
    pub fn reanchor_air_shadows(
        &mut self,
        sprites: &mut SpriteScene,
        terrain: &crate::terrain::TerrainIndex,
        observation: Option<(&crate::session::SessionHost, &RenderFramePacket)>,
    ) {
        for sample in &self.air_shadow_samples {
            let Some(sprite) = sprites.instances.get_mut(sample.index) else {
                continue;
            };
            let x = sprite.position[0].floor() as i32;
            let y = sprite.position[1].floor() as i32;
            if !sample.projectile
                && let Some((host, frame)) = observation
                && let Some(actor) = frame.entities.get(sample.entity_index)
                && actor.handle == sprite.entity
            {
                let Some(ground) =
                    super::shadow::receiver(actor, terrain, Some(host), frame.fog.as_ref())
                else {
                    sprite.opacity = 0.;
                    continue;
                };
                if (actor.z as f64 / crate::Q32) < f64::from(ground) {
                    sprite.opacity = 0.;
                }
                sprite.position[2] = ground;
            } else if (sample.cell != (x, y) || terrain.ramp(x, y).unwrap_or(0) != 0)
                && let Some(ground) =
                    terrain.ground_height([sprite.position[0], sprite.position[1]])
            {
                sprite.position[2] = ground;
            }
            self.depth_support.support_surface(sprite, terrain);
        }
    }
    /// Re-select fallback marker frames from the interpolated display packet.
    pub fn interpolate_markers(&mut self, sprites: &mut SpriteScene, frame: &RenderFramePacket) {
        for &(sprite_index, entity_index) in &self.marker_samples {
            if let (Some(sprite), Some(entity)) = (
                sprites.instances.get_mut(sprite_index),
                frame.entities.get(entity_index),
            ) {
                sprite.frame = self
                    .markers
                    .frame(entity.facing, entity.identity.display_house());
            }
        }
    }

    /// Reuses the asset cache; does not mutate simulation observations or turret aim.
    #[cfg(test)]
    pub fn interpolate_facing(
        &mut self,
        sprites: &mut SpriteScene,
        alpha: f32,
    ) -> Result<(), VisualError> {
        self.interpolate_facing_with_snaps(sprites, alpha, &HashSet::new())
    }

    pub fn interpolate_facing_with_snaps(
        &mut self,
        sprites: &mut SpriteScene,
        alpha: f32,
        snapped: &HashSet<Handle>,
    ) -> Result<(), VisualError> {
        let Some((config, assets)) = &mut self.assets else {
            return Ok(());
        };
        for sample in &self.body_samples {
            if snapped.contains(&sample.entity.handle) {
                continue;
            }
            let mut entity = sample.entity;
            let (config, mut assets) =
                assets.at(config, (entity.x >> 32) as i32, (entity.y >> 32) as i32);
            let def = sample
                .layer
                .and_then(|index| {
                    config
                        .layers(entity.template_id)
                        .get(index)
                        .map(|layer| &layer.visual)
                })
                .or_else(|| config.definition(entity.template_id));
            let facing = if sample.turret {
                entity.turret_facing.unwrap_or(entity.facing)
            } else {
                entity.facing
            };
            let mut overrides = def
                .map(|def| {
                    self.voxel_tracker
                        .overrides(def, &entity, facing, Some(sample.previous), alpha)
                })
                .unwrap_or_default();
            overrides.height_above_ground = sample.height_above_ground.map(|height| {
                sample.shadow_index.map_or(height, |shadow| {
                    let body = sprites.instances[sample.index].position[2];
                    let receiver = sprites.instances[shadow].position[2];
                    ((body - receiver) * 256.).round() as u32
                })
            });
            overrides.ground_gradient = sample.ground_pose.map(|(previous, current)| {
                super::ground_pose::interpolate(previous, current, alpha)
            });
            overrides.body_rock = sample.rock.map(|(previous, current)| {
                super::ground_pose::interpolate(previous, current, alpha)
            });
            if sample.turret {
                if let Some(previous_body) = sample.previous_body {
                    entity.facing = short_arc(previous_body, entity.facing, alpha);
                }
                if let Some(facing) = entity.turret_facing {
                    entity.turret_facing = Some(short_arc(sample.previous, facing, alpha));
                }
            } else {
                entity.facing = short_arc(sample.previous, entity.facing, alpha);
            }
            let resolved = if let Some(layer) = sample.layer {
                assets.resolve_layer_with_voxel(
                    config,
                    &entity,
                    layer,
                    sample.pose,
                    sample.ramp,
                    overrides,
                )?
            } else {
                assets.resolve_frame_with_voxel(
                    config,
                    &entity,
                    sample.pose,
                    sample.ramp,
                    sample.alternate,
                    overrides,
                )?
            };
            if let (Some(index), Some(shadow)) = (sample.shadow_index, resolved.shadow) {
                sprites.instances[index].frame = shadow;
            }
            sprites.instances[sample.index].frame = resolved.frame;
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

    #[test]
    fn airborne_shadow_uses_interpolated_receiver_cell() {
        use crate::{
            sprite::{SpriteFrame, SpriteInstance, SpriteScene},
            terrain::TerrainIndex,
        };
        use engine_render_proto::{Cell, Handle, TerrainPacket};
        use std::sync::Arc;
        let terrain = TerrainIndex::new(&TerrainPacket {
            cells: vec![
                Cell {
                    x: 0,
                    y: 0,
                    height: 0,
                    blocked: false,
                },
                Cell {
                    x: 1,
                    y: 0,
                    height: 1,
                    blocked: false,
                },
            ],
        });
        let frame =
            Arc::new(SpriteFrame::new(1, 1, 0, 0, vec![0, 0, 0, 255], vec![0.0]).with_darken());
        let mut scene = SpriteScene {
            instances: vec![SpriteInstance {
                entity: Handle(1),
                frame,
                position: [0.5, 0.5, 13.0 / 32.0],
                opacity: 1.0,
                tint: [1.0; 3],
                lighting: [1.0; 4],
                primary: false,
                pickable: false,
                pick_through: true,
                band: Default::default(),
                depth_offset: 0.0,
                color_mask: [0; 3],
                ignore_fog: false,
            }],
        };
        let mut visuals = super::SceneVisuals {
            air_shadow_samples: vec![super::AirShadow {
                index: 0,
                entity_index: 0,
                cell: (1, 0),
                projectile: false,
            }],
            ..Default::default()
        };
        visuals.reanchor_air_shadows(&mut scene, &terrain, None);
        assert_eq!(scene.instances[0].position[2], 0.0);
        scene.instances[0].position = [1.5, 0.5, 0.7];
        visuals.reanchor_air_shadows(&mut scene, &terrain, None);
        assert_eq!(
            scene.instances[0].position[2], 0.7,
            "same-cell receiver height is preserved"
        );
    }
}
