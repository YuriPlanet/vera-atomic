// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    sprite::{SpriteInstance, SpriteScene},
    visuals::{VisualAssets, VisualError},
};

impl Animation {
    pub fn append_deaths(
        &self,
        config: &VisualConfig,
        assets: &mut VisualAssets,
        scene: &mut SpriteScene,
        now: u64,
    ) -> Result<(), VisualError> {
        for death in &self.deaths {
            let entity = &death.entity;
            if !assets.has_template(entity.template_id) {
                continue;
            }
            let resolved = if let Some(index) = death.exit {
                assets.resolve_layer(
                    config,
                    entity,
                    index,
                    VisualPose::Idle {
                        elapsed_frames: death.duration - 1 - (now - death.frame),
                    },
                )?
            } else {
                assets.resolve_frame(
                    config,
                    entity,
                    death.action.map_or(
                        VisualPose::DeathByWarhead {
                            elapsed_frames: now - death.frame,
                            warhead: death.warhead,
                        },
                        |action| VisualPose::Action {
                            action,
                            elapsed_frames: now - death.frame,
                        },
                    ),
                )?
            };
            let _ = super::super::shadow::append(
                scene,
                entity,
                world(Point {
                    x: entity.x,
                    y: entity.y,
                    z: entity.z,
                }),
                &resolved,
                None,
                None,
            );
            scene.instances.push(SpriteInstance {
                entity: entity.handle,
                frame: resolved.frame,
                position: world(Point {
                    x: entity.x,
                    y: entity.y,
                    z: entity.z,
                }),
                opacity: resolved.opacity,
                tint: [1.0; 3],
                lighting: [1.0; 4],
                primary: false,
                pickable: false,
                pick_through: death.exit.is_some(),
                band: Default::default(),
                depth_offset: 0.0,
                color_mask: [0; 3],
                ignore_fog: false,
            });
        }
        Ok(())
    }
}
