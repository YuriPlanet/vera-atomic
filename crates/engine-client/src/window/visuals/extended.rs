// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded observer-local visual state; never part of the simulation.
use crate::{
    session::SessionHost,
    sprite::{SpriteInstance, SpriteScene},
    visuals::{DebrisStyle, VisualAssets, VisualConfig, VisualError, VisualPose},
};
use engine_map::{CellBounds, CellCoord};
use engine_render_proto::{
    Entity, Handle, Layer, RenderFramePacket,
    fx::{Cue, Point},
};
use engine_sim::{EntityId, ScopeTarget};
use std::collections::BTreeMap;

#[derive(Clone, Default)]
pub(super) struct StateTints(BTreeMap<Handle, [f32; 3]>);

impl StateTints {
    pub(super) fn observe(
        &mut self,
        frame: &RenderFramePacket,
        config: Option<&VisualConfig>,
        host: &SessionHost,
    ) {
        self.0.clear();
        let Some(config) = config.filter(|config| config.has_state_tints()) else {
            return;
        };
        for entity in &frame.entities {
            let Some(style) = config.state_tint(entity.template_id) else {
                continue;
            };
            let Some(id) = EntityId::from_wire(entity.handle.0) else {
                continue;
            };
            if host.sim().has_tag(ScopeTarget::Entity(id), style.tag) {
                self.0.insert(entity.handle, style.multiplier);
            }
        }
    }

    pub(super) fn apply(&self, scene: &mut SpriteScene) {
        if self.0.is_empty() {
            return;
        }
        for sprite in &mut scene.instances {
            if let Some(tint) = self.0.get(&sprite.entity) {
                sprite.tint = *tint;
            }
        }
    }
}

const MAX_DEBRIS: usize = 256;

#[derive(Clone, Copy)]
struct Fragment {
    template: u32,
    origin: [f32; 3],
    velocity: [f32; 3],
    frame: u64,
    duration: u16,
    facing: u16,
    spin: u16,
}

#[derive(Clone, Default)]
pub(super) struct Debris(Vec<Fragment>);

impl Debris {
    pub(super) fn count(&self) -> usize {
        self.0.len()
    }

    pub(super) fn retain_at(&mut self, frame: u64) {
        self.0
            .retain(|entry| frame.saturating_sub(entry.frame) < u64::from(entry.duration));
    }

    pub(super) fn capture(
        &mut self,
        cue: &Cue,
        point: Point,
        style: DebrisStyle,
        allowance: usize,
    ) -> usize {
        let count = usize::from(style.count)
            .min(MAX_DEBRIS.saturating_sub(self.0.len()))
            .min(allowance);
        for index in 0..count {
            let seed = engine_math::mix_u64(
                cue.frame ^ u64::from(cue.sequence).rotate_left(32) ^ index as u64,
            );
            let angle = f32::from(seed as u16) * std::f32::consts::TAU / 65_536.0;
            let speed = f32::from(style.speed) / 256.0;
            self.0.push(Fragment {
                template: style.template,
                origin: super::world(point),
                velocity: [
                    angle.cos() * speed,
                    angle.sin() * speed,
                    speed * (1.0 + f32::from((seed >> 16) as u8) / 255.0),
                ],
                frame: cue.frame,
                duration: style.ticks,
                facing: seed as u16,
                spin: ((seed >> 32) as u16 % 2048) + 256,
            });
        }
        usize::from(style.count) - count
    }

    pub(super) fn append(
        &self,
        config: &VisualConfig,
        assets: &mut VisualAssets,
        sprites: &mut SpriteScene,
        bounds: Option<CellBounds>,
        frame: u64,
    ) -> Result<(), VisualError> {
        for entry in &self.0 {
            if !assets.has_template(entry.template) {
                continue;
            }
            if config
                .definition(entry.template)
                .is_none_or(|def| !matches!(&def.kind, crate::visuals::VisualKind::Vxl { .. }))
            {
                continue;
            }
            let elapsed = frame.saturating_sub(entry.frame);
            let t = elapsed as f32;
            let position = [
                entry.origin[0] + entry.velocity[0] * t,
                entry.origin[1] + entry.velocity[1] * t,
                (entry.origin[2] + entry.velocity[2] * t - 0.015 * t * t).max(entry.origin[2]),
            ];
            if bounds.is_none_or(|bounds| {
                bounds
                    .index(CellCoord {
                        x: position[0].floor() as i32,
                        y: position[1].floor() as i32,
                    })
                    .is_none()
            }) {
                continue;
            }
            let entity = Entity {
                handle: Handle(u64::MAX),
                x: 0,
                y: 0,
                z: 0,
                layer: Layer::Ground,
                surface_id: 0,
                facing: entry
                    .facing
                    .wrapping_add(entry.spin.wrapping_mul(elapsed as u16)),
                house: 0,
                template_id: entry.template,
                blueprint_pending: false,
                health: None,
                turret_facing: None,
                teleport_seq: None,
            };
            let resolved = assets.resolve_frame(
                config,
                &entity,
                VisualPose::Idle {
                    elapsed_frames: elapsed,
                },
            )?;
            sprites.instances.push(SpriteInstance {
                entity: entity.handle,
                frame: resolved.frame,
                position,
                opacity: resolved.opacity * (1.0 - t / f32::from(entry.duration)),
                tint: [1.0; 3],
                lighting: [1.0; 4],
                primary: false,
                pickable: false,
                pick_through: true,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sprite::SpriteFrame;
    use engine_render_proto::fx::{CueKind, Pose};
    use std::sync::Arc;

    #[test]
    fn state_tint_preserves_picking_opacity_and_untagged_sprites() {
        let pixel = Arc::new(SpriteFrame::new(
            1,
            1,
            0,
            0,
            vec![255, 255, 255, 255],
            vec![0.0],
        ));
        let sprite = |id| SpriteInstance {
            entity: Handle(id),
            frame: Arc::clone(&pixel),
            position: [0.0; 3],
            opacity: 0.75,
            tint: [1.0; 3],
            lighting: [1.0; 4],
            primary: true,
            pickable: true,
            pick_through: false,
        };
        let mut scene = SpriteScene {
            instances: vec![sprite(1), sprite(2)],
        };
        let mut tints = StateTints::default();
        tints.0.insert(Handle(1), [1.0, 0.5, 0.25]);
        tints.apply(&mut scene);
        assert_eq!(scene.instances[0].tint, [1.0, 0.5, 0.25]);
        assert_eq!(scene.instances[0].opacity, 0.75);
        assert!(scene.instances[0].pickable);
        assert_eq!(scene.instances[1].tint, [1.0; 3]);
    }

    #[test]
    fn voxel_debris_has_a_bounded_lifetime_and_pool() {
        let rules =
            engine_schema::compile_ini("rules.ini", "[Entity:Tree]\n[Entity:Debris]\n").unwrap();
        let text = "[VisualEffects:Tree]\nDebris.Trigger=EntityDestroyed\nDebris.Visual=Debris\nDebris.Count=8\nDebris.Ticks=30\n[Visual:Debris]\nKind=VXL\nImage=x.vxl\nHVA=x.hva\nPalette=unittem.pal\n";
        let config =
            VisualConfig::compile("visuals.ini", text, &rules.rules, &rules.symbols).unwrap();
        let point = Point { x: 0, y: 0, z: 0 };
        let kind = CueKind::EntityDestroyed {
            entity: Handle(1),
            template: rules.symbols.template("Tree").unwrap().0,
            pose: Some(Pose {
                position: point,
                layer: Layer::Ground,
                surface_id: 0,
            }),
            warhead: None,
        };
        let style = config.debris(&kind).unwrap();
        let mut debris = Debris::default();
        let mut shared_limit = Debris::default();
        assert_eq!(
            shared_limit.capture(
                &Cue {
                    frame: 1,
                    sequence: 0,
                    kind
                },
                point,
                style,
                3
            ),
            5
        );
        assert_eq!(shared_limit.count(), 3);
        for sequence in 0..32 {
            let cue = Cue {
                frame: 1,
                sequence,
                kind,
            };
            assert_eq!(debris.capture(&cue, point, style, usize::MAX), 0);
        }
        assert_eq!(debris.0.len(), MAX_DEBRIS);
        assert_eq!(
            debris.capture(
                &Cue {
                    frame: 1,
                    sequence: 33,
                    kind
                },
                point,
                style,
                usize::MAX
            ),
            8
        );
        debris.retain_at(30);
        assert_eq!(debris.0.len(), MAX_DEBRIS);
        debris.retain_at(31);
        assert!(debris.0.is_empty());
    }
}
