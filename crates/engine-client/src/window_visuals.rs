// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;

use engine_assets::ArchiveSource;
use engine_client::{
    Camera,
    geometry::{Geometry, Vertex, marker_opacity},
    project, select,
    sprite::{SpriteInstance, SpriteScene, pick},
    terrain::TerrainIndex,
    visuals::{AssetLimits, VisualAssets, VisualConfig, VisualError},
};
use engine_map::{CellBounds, CellCoord};
use engine_render_proto::{
    Entity, Handle, RenderFramePacket,
    fx::{Cue, CueKind, Point},
};

mod animation;
mod cloak;
mod effects;
mod extended;
mod gauges;
mod markers;
#[cfg(test)]
mod runtime_tests;
mod shadow;
#[cfg(test)]
mod skirmish_tests;
mod subframe;
pub use effects::append_effects;
use effects::{Effect, Shape, Smudges};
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
    animation: animation::Animation,
    cloak: cloak::CloakFades,
    state_tints: extended::StateTints,
    debris: extended::Debris,
    body_samples: Vec<subframe::Sample>,
    effects: Vec<Effect>,
    smudges: Smudges,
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

    #[cfg(test)]
    fn effects(&self) -> &[Effect] {
        &self.effects
    }

    pub fn config(&self) -> Option<&VisualConfig> {
        self.assets.as_ref().map(|(config, _)| config)
    }

    pub fn copy_transients(&mut self, previous: &Self) {
        self.animation.copy_transients(&previous.animation);
        self.cloak.clone_from(&previous.cloak);
        self.state_tints.clone_from(&previous.state_tints);
        self.debris.clone_from(&previous.debris);
        self.effects.clone_from(&previous.effects);
        self.smudges.copy_from(&previous.smudges);
    }

    pub fn observe_cloak(
        &mut self,
        frame: &RenderFramePacket,
        host: &engine_client::session::SessionHost,
    ) {
        self.cloak
            .observe(frame, self.assets.as_ref().map(|(config, _)| config), host);
        self.state_tints
            .observe(frame, self.assets.as_ref().map(|(config, _)| config), host);
    }

    pub fn apply_cloak(&self, sprites: &mut SpriteScene, frame: u64, alpha: f32) {
        self.cloak.apply(sprites, frame, alpha);
        self.state_tints.apply(sprites);
    }

    pub fn update(
        &mut self,
        frame: &RenderFramePacket,
        cues: &[Cue],
        visual_alpha: &[Option<i64>],
    ) -> Result<usize, VisualError> {
        let now = frame.frame;
        self.effects.retain(|effect| effect.opacity(now) > 0.0);
        self.debris.retain_at(now);
        self.smudges.retain_at(now);
        self.animation
            .begin(now, self.assets.as_ref().map(|(config, _)| config));
        let mut dropped = 0;
        if let Some((config, _)) = &self.assets {
            for cue in cues {
                let death_on_map = matches!(cue.kind, CueKind::EntityDestroyed { pose: Some(pose), .. }
                    if self.in_map(pose.position));
                dropped += self.animation.capture(config, cue, now, death_on_map);
            }
        }

        self.sprites.instances.clear();
        self.body_samples.clear();
        self.authored_sprites = 0;
        for resource in frame.resources.iter() {
            if resource.amount <= 0 || resource.capacity <= 0 {
                continue;
            }
            let stage = ((i128::from(resource.amount.min(resource.capacity)) * 12 - 1)
                / i128::from(resource.capacity)
                + 1) as u8;
            let visual = if let Some((config, assets)) = &mut self.assets {
                assets.resolve_resource(
                    config,
                    resource.resource,
                    resource.amount,
                    resource.capacity,
                )?
            } else {
                None
            };
            self.sprites.instances.push(SpriteInstance {
                entity: Handle(u64::MAX),
                frame: visual.map_or_else(
                    || self.markers.resource(resource.resource, stage),
                    |value| value.frame,
                ),
                position: [
                    resource.x as f32 + 0.5,
                    resource.y as f32 + 0.5,
                    f32::from(resource.height) * (13.0 / 32.0) + 0.01,
                ],
                opacity: 1.0,
                tint: [1.0; 3],
                primary: false,
                pickable: false,
                pick_through: true,
            });
        }
        self.animation.index_targets(frame);
        if let Some((config, assets)) = &mut self.assets {
            self.animation
                .append_deaths(config, assets, &mut self.sprites, now)?;
        }
        for entity in &frame.entities {
            let position = world(Point {
                x: entity.x,
                y: entity.y,
                z: entity.z,
            });
            if let Some((config, assets)) = &mut self.assets
                && let Some(def) = config.definition(entity.template_id)
            {
                let sprite = self.animation.sample(config, *entity, now);
                let entity = &sprite.entity;
                let started = sprite.firing_since;
                let moving = sprite.moving_since;
                let layers = config.layers(entity.template_id);
                for (index, layer) in layers.iter().enumerate().filter(|(_, layer)| {
                    layer.behind && (!entity.blueprint_pending || layer.show_blueprint)
                }) {
                    let layer_pose = layer.pose_with_motion(now, started, moving);
                    let resolved = assets.resolve_layer(config, entity, index, layer_pose)?;
                    let shadow_index = shadow::append(
                        &mut self.sprites,
                        entity,
                        sprite.layer_anchor(layer, now, position),
                        &resolved,
                    );
                    if let Some(previous) = if layer.turret_facing {
                        sprite
                            .previous_turret_facing
                            .filter(|&old| Some(old) != entity.turret_facing)
                    } else {
                        sprite
                            .previous_body_facing
                            .filter(|&old| old != entity.facing)
                    } {
                        if let Some(shadow_index) = shadow_index {
                            self.body_samples.push(subframe::Sample {
                                index: shadow_index,
                                entity: *entity,
                                previous,
                                pose: layer_pose,
                                layer: Some(index),
                                turret: layer.turret_facing,
                                shadow: true,
                            });
                        }
                        self.body_samples.push(subframe::Sample {
                            index: self.sprites.instances.len(),
                            entity: *entity,
                            previous,
                            pose: layer_pose,
                            layer: Some(index),
                            turret: layer.turret_facing,
                            shadow: false,
                        });
                    }
                    self.sprites.instances.push(SpriteInstance {
                        entity: entity.handle,
                        frame: resolved.frame,
                        position: sprite.layer_anchor(layer, now, position),
                        opacity: resolved.opacity,
                        tint: [1.0; 3],
                        primary: false,
                        pickable: layer.pickable,
                        pick_through: false,
                    });
                }
                let pose = def.pose_with_motion(now, started, moving);
                let resolved = assets.resolve_frame(config, entity, pose)?;
                let shadow_index = shadow::append(&mut self.sprites, entity, position, &resolved);
                if let Some(previous) = sprite
                    .previous_body_facing
                    .filter(|&old| old != entity.facing)
                {
                    if let Some(index) = shadow_index {
                        self.body_samples.push(subframe::Sample {
                            index,
                            entity: *entity,
                            previous,
                            pose,
                            layer: None,
                            turret: false,
                            shadow: true,
                        });
                    }
                    self.body_samples.push(subframe::Sample {
                        index: self.sprites.instances.len(),
                        entity: *entity,
                        previous,
                        pose,
                        layer: None,
                        turret: false,
                        shadow: false,
                    });
                }
                self.sprites.instances.push(SpriteInstance {
                    entity: entity.handle,
                    frame: resolved.frame,
                    position,
                    opacity: resolved.opacity,
                    tint: [1.0; 3],
                    primary: true,
                    pickable: true,
                    pick_through: false,
                });
                for (index, layer) in layers.iter().enumerate().filter(|(_, layer)| {
                    !layer.behind && (!entity.blueprint_pending || layer.show_blueprint)
                }) {
                    let layer_pose = layer.pose_with_motion(now, started, moving);
                    let resolved = assets.resolve_layer(config, entity, index, layer_pose)?;
                    let shadow_index = shadow::append(
                        &mut self.sprites,
                        entity,
                        sprite.layer_anchor(layer, now, position),
                        &resolved,
                    );
                    if let Some(previous) = if layer.turret_facing {
                        sprite
                            .previous_turret_facing
                            .filter(|&old| Some(old) != entity.turret_facing)
                    } else {
                        sprite
                            .previous_body_facing
                            .filter(|&old| old != entity.facing)
                    } {
                        if let Some(shadow_index) = shadow_index {
                            self.body_samples.push(subframe::Sample {
                                index: shadow_index,
                                entity: *entity,
                                previous,
                                pose: layer_pose,
                                layer: Some(index),
                                turret: layer.turret_facing,
                                shadow: true,
                            });
                        }
                        self.body_samples.push(subframe::Sample {
                            index: self.sprites.instances.len(),
                            entity: *entity,
                            previous,
                            pose: layer_pose,
                            layer: Some(index),
                            turret: layer.turret_facing,
                            shadow: false,
                        });
                    }
                    self.sprites.instances.push(SpriteInstance {
                        entity: entity.handle,
                        frame: resolved.frame,
                        position: sprite.layer_anchor(layer, now, position),
                        opacity: resolved.opacity,
                        tint: [1.0; 3],
                        primary: false,
                        pickable: layer.pickable,
                        pick_through: false,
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
                    tint: [1.0; 3],
                    primary: true,
                    pickable: true,
                    pick_through: false,
                });
            }
        }
        self.animation.finish(now);
        for cue in cues {
            dropped += self.apply_effects(cue, now);
        }
        if let Some((config, assets)) = &mut self.assets {
            self.debris
                .append(config, assets, &mut self.sprites, self.bounds, now)?;
        }
        Ok(dropped)
    }

    fn apply_effects(&mut self, cue: &Cue, now: u64) -> usize {
        let Some(age) = now.checked_sub(cue.frame) else {
            return 0;
        };
        let config = self.assets.as_ref().map(|(config, _)| config);
        let muzzle = config.and_then(|config| {
            let facing = self.animation.muzzle_facing(config, cue, now);
            config.muzzle_facing(&cue.kind, facing)
        });
        let mut dropped = 0;
        if let Some(effect) = self.effect(cue, muzzle)
            && effect.opacity(now) > 0.0
        {
            if self.effects.len() + self.debris.count() < MAX_ACTIVE_EFFECTS {
                self.effects.push(effect);
            } else {
                dropped += 1;
            }
        }
        if let Some(config) = config
            && let Some(point) = cue_point(cue.kind).filter(|&point| self.in_map(point))
        {
            if let Some(style) = config.light(&cue.kind)
                && age < u64::from(style.ticks)
            {
                if self.effects.len() + self.debris.count() < MAX_ACTIVE_EFFECTS {
                    self.effects.push(Effect {
                        shape: Shape::Light {
                            center: world(point),
                            radius: f32::from(style.radius) * engine_client::HALF_WIDTH / 256.0,
                        },
                        color: style.color.map(|channel| f32::from(channel) / 255.0),
                        frame: cue.frame,
                        duration: u64::from(style.ticks),
                    });
                } else {
                    dropped += 1;
                }
            }
            if let Some(style) = config.debris(&cue.kind)
                && age < u64::from(style.ticks)
            {
                let allowance =
                    MAX_ACTIVE_EFFECTS.saturating_sub(self.effects.len() + self.debris.count());
                dropped += self.debris.capture(cue, point, style, allowance);
            }
            if let Some(style) = config.particles(&cue.kind)
                && age < u64::from(style.ticks)
            {
                let emitter = muzzle.unwrap_or(point);
                if self.in_map(emitter) {
                    let available =
                        MAX_ACTIVE_EFFECTS.saturating_sub(self.effects.len() + self.debris.count());
                    let count = usize::from(style.count).min(available);
                    self.effects.extend(
                        (0..count as u8).map(|index| Effect::particle(cue, emitter, style, index)),
                    );
                    dropped += usize::from(style.count) - count;
                }
            }
            if let Some(style) = config.smudge(&cue.kind)
                && age < u64::from(style.ticks)
                && !self.smudges.insert(point, cue, style)
            {
                dropped += 1;
            }
        }
        dropped
    }

    fn effect(&self, cue: &Cue, muzzle: Option<Point>) -> Option<Effect> {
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
                let muzzle = muzzle.unwrap_or(source_pose.position);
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
        let cell = CellCoord {
            x: (point.x >> 32) as i32,
            y: (point.y >> 32) as i32,
        };
        self.bounds
            .is_some_and(|bounds| bounds.index(cell).is_some())
    }
}

fn cue_point(cue: CueKind) -> Option<Point> {
    use CueKind::*;
    match cue {
        WeaponFired {
            source_pose: pose, ..
        }
        | ProjectileLaunched { pose, .. }
        | ProjectileArrived { pose, .. }
        | UnitProduced { pose, .. }
        | BlueprintPlaced { pose, .. } => Some(pose.position),
        EntityDestroyed { pose, .. } | DamageApplied { pose, .. } => pose.map(|pose| pose.position),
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
                    warhead: None,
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
