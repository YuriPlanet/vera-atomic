// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    sprite::{SpriteInstance, SpriteScene},
    terrain::TerrainIndex,
    visuals::{VisualAssets, VisualError},
};

impl Animation {
    pub fn append_deaths(
        &self,
        config: &VisualConfig,
        assets: &mut VisualAssets,
        scene: &mut SpriteScene,
        now: u64,
        terrain: Option<&TerrainIndex>,
        #[cfg(test)] mut audit: Option<&mut crate::visuals::audit::Recorder>,
    ) -> Result<(), VisualError> {
        for death in &self.deaths {
            let mut entity = death.entity;
            let (config, mut assets) =
                assets.at(config, (entity.x >> 32) as i32, (entity.y >> 32) as i32);
            if !assets.has_template(entity.template_id) {
                continue;
            }
            let age = now - death.frame;
            let pose = match death.motion {
                DeathMotion::Exit(_) => VisualPose::Idle {
                    elapsed_frames: death.duration - 1 - age,
                },
                DeathMotion::Warhead(warhead) => VisualPose::DeathByWarhead {
                    elapsed_frames: age,
                    warhead,
                },
                DeathMotion::Action(action) => VisualPose::Action {
                    action,
                    elapsed_frames: age,
                },
                DeathMotion::Air(fall) => fall.sample(&mut entity, age),
            };
            let resolved = if let DeathMotion::Exit(index) = death.motion {
                assets.resolve_layer(config, &entity, index, pose)?
            } else {
                assets.resolve_frame(config, &entity, pose)?
            };
            let position = world(Point {
                x: entity.x,
                y: entity.y,
                z: entity.z,
            });
            let (receiver, band) = if let DeathMotion::Air(fall) = death.motion {
                (
                    Some(fall.receiver()),
                    super::super::depth_bias::band(
                        &entity,
                        config.definition(entity.template_id),
                        terrain,
                    ),
                )
            } else {
                (None, Default::default())
            };
            let _ = super::super::shadow::append_on_receiver(
                scene, &entity, position, &resolved, receiver, None,
            );
            scene.instances.push(SpriteInstance {
                entity: entity.handle,
                frame: resolved.frame,
                position,
                opacity: resolved.opacity,
                tint: [1.0; 3],
                lighting: [1.0; 4],
                primary: false,
                pickable: false,
                pick_through: matches!(death.motion, DeathMotion::Exit(_)),
                band,
                depth_offset: 0.0,
                color_mask: [0; 3],
                ignore_fog: false,
            });
            #[cfg(test)]
            if matches!(death.motion, DeathMotion::Air(_))
                && let Some(audit) = audit.as_deref_mut()
            {
                audit.death_sprite(config, &entity, pose, scene.instances.last().unwrap());
            }
        }
        Ok(())
    }
}
