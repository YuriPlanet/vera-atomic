// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};

use engine_assets::ArchiveSource;
use engine_client::{
    Camera,
    geometry::{Geometry, Vertex, marker_opacity},
    project, select,
    sprite::{SpriteInstance, SpriteScene, pick, world_depth},
    terrain::TerrainIndex,
    visuals::{AssetLimits, VisualAssets, VisualConfig, VisualError, VisualPose},
};
use engine_map::CellBounds;
use engine_math::SimFixed;
use engine_render_proto::{
    Entity, Handle, RenderFramePacket,
    fx::{Cue, CueKind, Point},
};

mod gauges;
mod markers;
pub use gauges::{append_meters, meter_colors};

const MAX_ACTIVE_EFFECTS: usize = 2_048;
const Q32: f64 = 4_294_967_296.0;

#[derive(Default)]
pub struct SceneVisuals {
    assets: Option<(VisualConfig, VisualAssets)>,
    bounds: Option<CellBounds>,
    markers: markers::MarkerFrames,
    pub sprites: SpriteScene,
    pub authored_sprites: usize,
    firing: BTreeMap<Handle, (u64, u64)>,
    effects: Vec<Effect>,
}

pub enum Shape {
    Flare { center: [f32; 3], radius: f32 },
    Beam { from: [f32; 3], to: [f32; 3] },
}

pub struct Effect {
    pub shape: Shape,
    pub color: [f32; 3],
    frame: u64,
    duration: u64,
}

impl Effect {
    pub fn opacity(&self, frame: u64) -> f32 {
        1.0 - frame.saturating_sub(self.frame) as f32 / self.duration as f32
    }
}

fn world(point: Point) -> [f32; 3] {
    [point.x, point.y, point.z].map(|part| (part as f64 / Q32) as f32)
}

pub fn select_visible(
    camera: &Camera,
    terrain: &TerrainIndex,
    entities: &[Entity],
    sprites: &SpriteScene,
    start: [f32; 2],
    end: [f32; 2],
) -> BTreeSet<Handle> {
    let click = (start[0] - end[0]).hypot(start[1] - end[1]) < 5.0;
    if !click || sprites.instances.is_empty() {
        return select(camera, entities, start, end);
    }
    pick(camera, terrain, sprites, end).into_iter().collect()
}

pub fn append_effects(geometry: &mut Geometry, effects: &[Effect], frame: u64) {
    for effect in effects {
        let [r, g, b] = effect.color;
        let color = [r, g, b, effect.opacity(frame)];
        match effect.shape {
            Shape::Flare { center, radius } => {
                let [wx, wy, wz] = center;
                let [x, y] = project(wx, wy, wz + 0.25);
                append_quad(
                    geometry,
                    [
                        [x - radius, y],
                        [x, y - radius],
                        [x + radius, y],
                        [x, y + radius],
                    ],
                    color,
                    world_depth([wx, wy, wz + 0.25]),
                );
            }
            Shape::Beam { from, to } => {
                let [ax, ay] = project(from[0], from[1], from[2]);
                let [bx, by] = project(to[0], to[1], to[2]);
                let [dx, dy] = [bx - ax, by - ay];
                let length = dx.hypot(dy);
                if length < 0.1 {
                    continue;
                }
                let [nx, ny] = [-dy / length, dx / length];
                let segments = ((length / 20.0).ceil() as u32).clamp(1, 16);
                for i in 0..segments {
                    let start = i as f32 / segments as f32;
                    let end = (i + 1) as f32 / segments as f32;
                    let middle = (start + end) * 0.5;
                    let [x0, y0] = [ax + dx * start, ay + dy * start];
                    let [x1, y1] = [ax + dx * end, ay + dy * end];
                    append_quad(
                        geometry,
                        [
                            [x0 - nx, y0 - ny],
                            [x0 + nx, y0 + ny],
                            [x1 + nx, y1 + ny],
                            [x1 - nx, y1 - ny],
                        ],
                        color,
                        world_depth(std::array::from_fn(|axis| {
                            from[axis] + (to[axis] - from[axis]) * middle
                        })),
                    );
                }
            }
        }
    }
}

fn append_quad(geometry: &mut Geometry, corners: [[f32; 2]; 4], color: [f32; 4], depth: f32) {
    let vertices = [0, 1, 2, 0, 2, 3].map(|i| Vertex {
        position: corners[i],
        color,
        depth: 0.0,
    });
    geometry.append_effect(&vertices, depth);
}

impl SceneVisuals {
    pub fn new(bounds: Option<CellBounds>) -> Self {
        Self {
            bounds,
            ..Self::default()
        }
    }

    pub fn load(
        config: VisualConfig,
        source: &impl ArchiveSource,
        bounds: Option<CellBounds>,
    ) -> Result<Self, VisualError> {
        let assets = VisualAssets::load(&config, source, AssetLimits::default())?;
        Ok(Self {
            assets: Some((config, assets)),
            ..Self::new(bounds)
        })
    }

    pub fn effects(&self) -> &[Effect] {
        &self.effects
    }

    pub fn update(
        &mut self,
        frame: &RenderFramePacket,
        cues: &[Cue],
        visual_alpha: &[Option<i64>],
    ) -> Result<usize, VisualError> {
        let now = frame.frame;
        self.effects.retain(|effect| effect.opacity(now) > 0.0);
        self.firing.retain(|_, (_, end)| now < *end);
        let mut dropped = 0;
        for cue in cues {
            if let CueKind::EntityDestroyed { entity, .. } = cue.kind {
                self.firing.remove(&entity);
            }
            if let CueKind::WeaponFired {
                source,
                source_template,
                ..
            } = cue.kind
                && let Some((config, _)) = &self.assets
                && let Some(fire) = config.definition(source_template).and_then(|def| def.fire)
            {
                let duration = u64::from(fire.frames) * u64::from(fire.ticks_per_frame);
                let end = cue.frame.saturating_add(duration);
                if now < end
                    && (self.firing.len() < engine_sim::MAX_ENTITIES
                        || self.firing.contains_key(&source))
                {
                    self.firing.insert(source, (cue.frame, end));
                }
            }
            if let Some(effect) = self.effect(cue)
                && effect.opacity(now) > 0.0
            {
                if self.effects.len() < MAX_ACTIVE_EFFECTS {
                    self.effects.push(effect);
                } else {
                    dropped += 1;
                }
            }
        }

        self.sprites.instances.clear();
        self.authored_sprites = 0;
        for entity in &frame.entities {
            let (sprite, opacity) = if let Some((config, assets)) = &mut self.assets
                && config.definition(entity.template_id).is_some()
            {
                let pose = self.firing.get(&entity.handle).map_or(
                    VisualPose::Idle {
                        elapsed_frames: now,
                    },
                    |(started, _)| VisualPose::Firing {
                        elapsed_frames: now.saturating_sub(*started),
                    },
                );
                let resolved = assets.resolve_frame(config, entity, pose)?;
                self.authored_sprites += 1;
                (resolved.frame, resolved.opacity)
            } else {
                (
                    self.markers.frame(entity.facing, entity.house),
                    marker_opacity(entity, visual_alpha),
                )
            };
            self.sprites.instances.push(SpriteInstance {
                entity: entity.handle,
                frame: sprite,
                position: world(Point {
                    x: entity.x,
                    y: entity.y,
                    z: entity.z,
                }),
                opacity,
            });
        }
        Ok(dropped)
    }

    fn effect(&self, cue: &Cue) -> Option<Effect> {
        let config = self.assets.as_ref().map(|(config, _)| config);
        let flare = |position, radius, color, duration| {
            self.in_map(position).then(|| Effect {
                shape: Shape::Flare {
                    center: world(position),
                    radius,
                },
                color,
                frame: cue.frame,
                duration,
            })
        };
        match cue.kind {
            CueKind::WeaponFired {
                source_pose,
                target,
                ..
            } => {
                if !self.in_map(source_pose.position) {
                    return None;
                }
                let muzzle = config
                    .and_then(|config| config.muzzle(&cue.kind))
                    .unwrap_or(source_pose.position);
                if let Some((_, aim)) = target
                    && config.is_some_and(|config| config.is_beam(&cue.kind))
                    && self.in_map(aim.position)
                {
                    Some(Effect {
                        shape: Shape::Beam {
                            from: world(muzzle),
                            to: world(aim.position),
                        },
                        color: [1.0, 0.35, 0.14],
                        frame: cue.frame,
                        duration: 3,
                    })
                } else {
                    flare(muzzle, 7.0, [1.0, 0.78, 0.25], 2)
                }
            }
            CueKind::ProjectileArrived { pose, .. } => {
                flare(pose.position, 9.0, [1.0, 0.63, 0.26], 4)
            }
            CueKind::DamageApplied { pose, .. } => flare(pose?.position, 5.0, [1.0, 0.7, 0.33], 3),
            CueKind::EntityDestroyed { pose, .. } => {
                flare(pose?.position, 15.0, [1.0, 0.38, 0.1], 6)
            }
            CueKind::UnitProduced { .. }
            | CueKind::BlueprintPlaced { .. }
            | CueKind::ProjectileLaunched { .. } => None,
        }
    }

    fn in_map(&self, point: Point) -> bool {
        let position = engine_sim::Position {
            x: SimFixed::from_bits(point.x),
            y: SimFixed::from_bits(point.y),
        };
        self.bounds
            .is_some_and(|bounds| bounds.index(position.cell_floor()).is_some())
    }
}

#[cfg(test)]
mod retail_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_render_proto::{Layer, fx::Pose};

    #[test]
    fn draws_only_cues_inside_the_snapshot_bounds() {
        let map = StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
        .unwrap();
        let frame = RenderFramePacket {
            frame: 9,
            ..Default::default()
        };
        let cue = |sequence, x, destroys| {
            let entity = Handle(1);
            let template = 0;
            let pose = Some(Pose {
                position: Point { x, y: 0, z: 0 },
                layer: Layer::Ground,
                surface_id: 0,
            });
            let kind = if destroys {
                CueKind::EntityDestroyed {
                    entity,
                    template,
                    pose,
                }
            } else {
                CueKind::DamageApplied {
                    entity,
                    template,
                    pose,
                }
            };
            Cue {
                frame: frame.frame,
                sequence,
                kind,
            }
        };
        let mut visuals = SceneVisuals::new(map.bounds());
        visuals
            .update(
                &frame,
                &[cue(0, -1, false), cue(1, -1, true), cue(2, 0, false)],
                &[],
            )
            .unwrap();
        assert_eq!(visuals.effects().len(), 1);
        assert!(matches!(
            visuals.effects()[0].shape,
            Shape::Flare {
                center: [0.0, 0.0, 0.0],
                ..
            }
        ));
    }
}
