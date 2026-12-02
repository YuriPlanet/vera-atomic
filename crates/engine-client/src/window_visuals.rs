// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};

use engine_assets::ArchiveSource;
use engine_client::{
    Camera,
    geometry::{Geometry, Vertex, marker_opacity},
    project, select,
    sprite::{SpriteInstance, SpriteScene, pick},
    terrain::TerrainIndex,
    visuals::{AssetLimits, VisualAssets, VisualConfig, VisualError},
};
use engine_map::CellBounds;
use engine_math::SimFixed;
use engine_render_proto::{
    Entity, Handle, RenderFramePacket,
    fx::{Cue, CueKind, Point},
};

mod gauges;
mod markers;
#[cfg(test)]
mod skirmish_tests;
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

#[derive(Clone)]
pub enum Shape {
    Flare { center: [f32; 3], radius: f32 },
    Beam { from: [f32; 3], to: [f32; 3] },
}

#[derive(Clone)]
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
                let depth = geometry.depth_at([wx, wy, wz]) + 0.25 * (15.0 / (13.0 / 32.0));
                append_quad(
                    geometry,
                    [
                        [x - radius, y],
                        [x, y - radius],
                        [x + radius, y],
                        [x, y + radius],
                    ],
                    color,
                    depth,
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
                    let depth = geometry.depth_at(std::array::from_fn(|axis| {
                        from[axis] + (to[axis] - from[axis]) * middle
                    }));
                    append_quad(
                        geometry,
                        [
                            [x0 - nx, y0 - ny],
                            [x0 + nx, y0 + ny],
                            [x1 + nx, y1 + ny],
                            [x1 - nx, y1 - ny],
                        ],
                        color,
                        depth,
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

    pub fn config(&self) -> Option<&VisualConfig> {
        self.assets.as_ref().map(|(config, _)| config)
    }

    pub fn copy_transients(&mut self, previous: &Self) {
        self.firing.clone_from(&previous.firing);
        self.effects.clone_from(&previous.effects);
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
                && let Some(duration) = config.fire_duration(source_template)
            {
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
            let position = world(Point {
                x: entity.x,
                y: entity.y,
                z: entity.z,
            });
            if let Some((config, assets)) = &mut self.assets
                && let Some(def) = config.definition(entity.template_id)
            {
                let started = self.firing.get(&entity.handle).map(|(started, _)| *started);
                let layers = config.layers(entity.template_id);
                for (index, layer) in layers.iter().enumerate().filter(|(_, layer)| {
                    layer.behind && (!entity.blueprint_pending || layer.show_blueprint)
                }) {
                    let layer_pose = layer.pose(now, started);
                    let resolved = assets.resolve_layer(config, entity, index, layer_pose)?;
                    self.sprites.instances.push(SpriteInstance {
                        entity: entity.handle,
                        frame: resolved.frame,
                        position,
                        opacity: resolved.opacity,
                        primary: false,
                        pickable: layer.pickable,
                    });
                }
                let pose = def.pose(now, started);
                let resolved = assets.resolve_frame(config, entity, pose)?;
                self.sprites.instances.push(SpriteInstance {
                    entity: entity.handle,
                    frame: resolved.frame,
                    position,
                    opacity: resolved.opacity,
                    primary: true,
                    pickable: true,
                });
                for (index, layer) in layers.iter().enumerate().filter(|(_, layer)| {
                    !layer.behind && (!entity.blueprint_pending || layer.show_blueprint)
                }) {
                    let layer_pose = layer.pose(now, started);
                    let resolved = assets.resolve_layer(config, entity, index, layer_pose)?;
                    self.sprites.instances.push(SpriteInstance {
                        entity: entity.handle,
                        frame: resolved.frame,
                        position,
                        opacity: resolved.opacity,
                        primary: false,
                        pickable: layer.pickable,
                    });
                }
                self.authored_sprites += 1;
                continue;
            } else {
                let frame = if entity.blueprint_pending {
                    self.markers.blueprint()
                } else {
                    self.markers.frame(entity.facing, entity.house)
                };
                self.sprites.instances.push(SpriteInstance {
                    entity: entity.handle,
                    frame,
                    position,
                    opacity: marker_opacity(entity, visual_alpha),
                    primary: true,
                    pickable: true,
                });
            }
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
                source_pose, aim, ..
            } => {
                if !self.in_map(source_pose.position) {
                    return None;
                }
                let muzzle = config
                    .and_then(|config| config.muzzle(&cue.kind))
                    .unwrap_or(source_pose.position);
                if config.is_some_and(|config| config.is_beam(&cue.kind))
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

/// A short-lived visual-only confirmation around an entity selected as a target.
/// Duration and successful-command detection are owned by the window.
pub fn append_target_indicator(geometry: &mut Geometry, frame: &RenderFramePacket, handle: Handle) {
    let Some(entity) = frame.entities.iter().find(|entity| entity.handle == handle) else {
        return;
    };
    let position = world(Point {
        x: entity.x,
        y: entity.y,
        z: entity.z,
    });
    let p = project(position[0], position[1], position[2]);
    let points = [
        [p[0], p[1] - 12.0],
        [p[0] + 19.0, p[1]],
        [p[0], p[1] + 12.0],
        [p[0] - 19.0, p[1]],
    ];
    let mut vertices = Vec::with_capacity(24);
    for index in 0..4 {
        let a = points[index];
        let b = points[(index + 1) % 4];
        let d = [b[0] - a[0], b[1] - a[1]];
        let length = d[0].hypot(d[1]);
        let n = [-d[1] / length * 1.5, d[0] / length * 1.5];
        let corners = [
            [a[0] + n[0], a[1] + n[1]],
            [b[0] + n[0], b[1] + n[1]],
            [b[0] - n[0], b[1] - n[1]],
            [a[0] - n[0], a[1] - n[1]],
        ];
        vertices.extend([0, 1, 2, 0, 2, 3].map(|i| Vertex {
            position: corners[i],
            color: [1.0, 0.8, 0.1, 1.0],
            depth: 0.0,
        }));
    }
    geometry.append_overlay(&vertices);
}

#[cfg(test)]
mod retail_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use engine_client::geometry::Draw;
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

    fn blueprint() -> Entity {
        Entity {
            handle: Handle(7),
            x: 0,
            y: 0,
            z: 0,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            house: 0,
            template_id: 0,
            blueprint_pending: true,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        }
    }

    #[test]
    fn unmapped_blueprint_uses_visible_cached_sprite_and_alpha_picking() {
        let entity = blueprint();
        let frame = RenderFramePacket {
            entities: vec![entity],
            ..Default::default()
        };
        let mut visuals = SceneVisuals::default();
        visuals.update(&frame, &[], &[Some(1_i64 << 30)]).unwrap();
        assert_eq!(visuals.authored_sprites, 0);
        assert_eq!(visuals.sprites.instances[0].opacity, 0.25);
        let first = visuals.sprites.instances[0].frame.clone();
        visuals.update(&frame, &[], &[Some(1_i64 << 30)]).unwrap();
        assert!(std::sync::Arc::ptr_eq(
            &first,
            &visuals.sprites.instances[0].frame
        ));
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [80.0; 2],
        };
        let terrain = TerrainIndex::new(&engine_render_proto::TerrainPacket::default());
        assert_eq!(
            pick(&camera, &terrain, &visuals.sprites, [40.5, 40.5]),
            Some(entity.handle)
        );
        assert_eq!(
            pick(&camera, &terrain, &visuals.sprites, [27.5, 23.5]),
            None
        );
    }

    #[test]
    fn target_indicator_is_visual_only_and_ignores_missing_entities() {
        let entity = blueprint();
        let frame = RenderFramePacket {
            entities: vec![entity],
            ..Default::default()
        };
        let sprites = SpriteScene::default();
        let mut geometry = Geometry::empty(&sprites);
        append_target_indicator(&mut geometry, &frame, Handle(99));
        assert!(geometry.vertices.is_empty());
        append_target_indicator(&mut geometry, &frame, entity.handle);
        assert_eq!(geometry.vertices.len(), 24);
        assert_eq!(geometry.commands, vec![Draw::Dynamic(0..24)]);
        assert!(
            geometry
                .vertices
                .iter()
                .all(|vertex| vertex.color == [1.0, 0.8, 0.1, 1.0])
        );
        assert!(sprites.instances.is_empty());
    }

    #[test]
    fn attached_parts_follow_blueprint_visibility_alpha_and_primary_anchor() {
        use engine_assets::{ArchiveSource, AssetError, SharedBytes};
        use engine_schema::compile_ini;
        use std::sync::Arc;
        struct Source;
        impl ArchiveSource for Source {
            fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
                let bytes = if name.eq_ignore_ascii_case("unit.pal") {
                    vec![10; 768]
                } else if name.eq_ignore_ascii_case("unit.shp") {
                    let mut bytes = Vec::new();
                    for value in [0_u16, 2, 2, 1, 1, 1, 2, 2] {
                        bytes.extend_from_slice(&value.to_le_bytes());
                    }
                    bytes.extend_from_slice(&[0; 12]);
                    bytes.extend_from_slice(&32_u32.to_le_bytes());
                    bytes.extend_from_slice(&[0, 16, 31, 10]);
                    bytes
                } else {
                    return Ok(None);
                };
                Ok(Some(Arc::<[u8]>::from(bytes).into()))
            }
        }
        let compiled = compile_ini(
            "rules",
            "[Entity:Plan]\nBlueprint=yes\nFootprint=Offset(0,0)\n",
        )
        .unwrap();
        let config = VisualConfig::compile("visual", "[Visual:Plan]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\n[Layer:Plan:Bib]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nOrder=Behind\n[Layer:Plan:Light]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nBlueprint=Show\nPickable=yes\n", &compiled.rules, &compiled.symbols).unwrap();
        let mut visuals = SceneVisuals::load(config, &Source, None).unwrap();
        let mut entity = blueprint();
        entity.template_id = compiled.symbols.template("Plan").unwrap().0;
        let mut frame = RenderFramePacket {
            entities: vec![entity],
            ..Default::default()
        };
        visuals.update(&frame, &[], &[]).unwrap();
        assert_eq!(visuals.authored_sprites, 1);
        assert_eq!(visuals.sprites.instances.len(), 2);
        assert!(visuals.sprites.instances[0].primary);
        assert!(!visuals.sprites.instances[1].primary && visuals.sprites.instances[1].pickable);
        assert!(
            visuals
                .sprites
                .instances
                .iter()
                .all(|part| part.entity == entity.handle && part.opacity == 0.5)
        );
        frame.entities[0].blueprint_pending = false;
        visuals.update(&frame, &[], &[]).unwrap();
        let parts = &visuals.sprites.instances;
        assert_eq!(parts.len(), 3);
        assert!(!parts[0].primary && !parts[0].pickable);
        assert!(parts[1].primary && parts[1].pickable);
        assert!(!parts[2].primary && parts[2].pickable);
        assert!(
            parts
                .iter()
                .all(|part| part.opacity == 1.0 && part.position == parts[1].position)
        );
        assert!(Arc::ptr_eq(&parts[0].frame, &parts[1].frame));
    }

    #[test]
    fn firing_parts_return_to_global_idle_after_their_own_windows() {
        use engine_assets::{AssetError, SharedBytes};
        use engine_schema::compile_ini;
        use std::sync::Arc;
        struct Source;
        impl ArchiveSource for Source {
            fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
                let bytes = if name == "unit.pal" {
                    vec![10; 768]
                } else if name == "unit.shp" {
                    let mut bytes = Vec::new();
                    for value in [0_u16, 1, 1, 6] {
                        bytes.extend_from_slice(&value.to_le_bytes());
                    }
                    for index in 0..6_u32 {
                        for value in [0_u16, 0, 1, 1] {
                            bytes.extend_from_slice(&value.to_le_bytes());
                        }
                        bytes.extend_from_slice(&[0; 12]);
                        bytes.extend_from_slice(&(152 + index).to_le_bytes());
                    }
                    bytes.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
                    bytes
                } else {
                    return Ok(None);
                };
                Ok(Some(Arc::<[u8]>::from(bytes).into()))
            }
        }
        let compiled = compile_ini("rules", "[Entity:Unit]\n").unwrap();
        let config = VisualConfig::compile("visual", "[Visual:Unit]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nIdle.Frames=2\n[Layer:Unit:Long]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nIdle.Frames=2\nFire.Start=2\nFire.Frames=4\n[Layer:Unit:Short]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nIdle.Frames=2\nFire.Start=2\nFire.Frames=2\n", &compiled.rules, &compiled.symbols).unwrap();
        let mut visuals = SceneVisuals::load(config, &Source, None).unwrap();
        let mut entity = blueprint();
        entity.blueprint_pending = false;
        entity.template_id = compiled.symbols.template("Unit").unwrap().0;
        let pose = Pose {
            position: Point { x: 0, y: 0, z: 0 },
            layer: Layer::Ground,
            surface_id: 0,
        };
        let cue = Cue {
            frame: 5,
            sequence: 0,
            kind: CueKind::WeaponFired {
                source: entity.handle,
                source_template: entity.template_id,
                weapon_slot: 0,
                weapon_index: 0,
                ability: 0,
                source_pose: pose,
                facing: 0,
                target: None,
                aim: pose,
            },
        };
        let mut frame = RenderFramePacket {
            frame: 5,
            entities: vec![entity],
            ..Default::default()
        };
        visuals.update(&frame, &[cue], &[]).unwrap();
        let parts = &visuals.sprites.instances;
        assert!(!Arc::ptr_eq(&parts[0].frame, &parts[1].frame));
        assert!(Arc::ptr_eq(&parts[1].frame, &parts[2].frame));
        let idle_at_five = parts[0].frame.clone();
        frame.frame = 7;
        visuals.update(&frame, &[], &[]).unwrap();
        let parts = &visuals.sprites.instances;
        assert!(Arc::ptr_eq(&parts[0].frame, &idle_at_five));
        assert!(!Arc::ptr_eq(&parts[0].frame, &parts[1].frame));
        assert!(Arc::ptr_eq(&parts[0].frame, &parts[2].frame));
        frame.frame = 9;
        visuals.update(&frame, &[], &[]).unwrap();
        let parts = &visuals.sprites.instances;
        assert!(
            parts
                .iter()
                .all(|part| Arc::ptr_eq(&part.frame, &idle_at_five))
        );
    }
}
