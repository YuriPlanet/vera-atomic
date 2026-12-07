// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    Camera,
    geometry::{Geometry, Vertex, marker_opacity},
    project, select,
    sprite::{SpriteInstance, SpriteScene, pick},
    terrain::TerrainIndex,
    visuals::{AssetLimits, VisualAssets, VisualConfig, VisualError, VisualPose},
};
use engine_assets::ArchiveSource;
use engine_map::{CellBounds, CellCoord};
use engine_render_proto::{
    Entity, Handle, RenderFramePacket,
    fx::{Cue, CueKind, Point},
};

mod animation;
mod animation_pool;
mod building;
#[cfg(test)]
mod building_tests;
mod cloak;
mod connectivity;
mod cue_effects;
mod effects;
mod emitters;
mod extended;
mod gauges;
mod illumination;
mod infantry;
mod markers;
mod observe;
#[cfg(test)]
mod retail_shadow_assets_tests;
#[cfg(test)]
mod retail_wall_tests;
#[cfg(test)]
mod runtime_selection_tests;
#[cfg(test)]
pub(crate) mod runtime_tests;
#[cfg(test)]
mod sandbox_capture;
#[cfg(test)]
mod scale_capture;
mod shadow;
#[cfg(test)]
mod skirmish_tests;
mod state_tints;
mod subframe;
mod voxel_pose;
#[cfg(test)]
pub use effects::append_effects;
pub use effects::append_effects_interpolated;
use effects::{Effect, Shape, Smudges};
pub use gauges::{append_meters, meter_colors};
pub(super) use illumination::SceneLighting;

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
    voxel_tracker: voxel_pose::VoxelTracker,
    animation_pool: animation_pool::Pool,
    building: building::Slots,
    cloak: cloak::CloakFades,
    state_tints: state_tints::StateTints,
    debris: extended::Debris,
    body_samples: Vec<subframe::Sample>,
    air_shadow_samples: Vec<(usize, (i32, i32))>,
    infantry_water: Option<infantry::WaterIndex>,
    marker_samples: Vec<(usize, usize)>,
    effects: Vec<Effect>,
    emitters: emitters::Emitters,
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
        let mut selected = select(camera, entities, start, end);
        if !sprites.instances.is_empty() {
            let allowed = selectable_sprites(sprites);
            selected.retain(|handle| allowed.contains(handle));
        }
        return selected;
    }
    pick(camera, terrain, sprites, end).into_iter().collect()
}

pub fn selectable_sprites(sprites: &SpriteScene) -> BTreeSet<Handle> {
    sprites
        .instances
        .iter()
        .filter(|item| item.primary && item.pickable && !item.pick_through)
        .map(|item| item.entity)
        .collect()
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

    pub(super) fn take_animation_audio(
        &mut self,
        audio: Option<&crate::presentation::audio::AudioConfig>,
        frame: u64,
    ) -> Vec<engine_render_proto::fx::AudioTrigger> {
        self.animation_pool
            .take_sounds()
            .into_iter()
            .filter_map(|event| {
                audio?.trigger_animation(
                    &event.name,
                    event.start,
                    event.frame.max(frame),
                    event.sequence,
                    event.position,
                )
            })
            .collect()
    }

    pub fn copy_transients(&mut self, previous: &Self) {
        self.animation.copy_transients(&previous.animation);
        self.voxel_tracker.clone_from(&previous.voxel_tracker);
        if self
            .config()
            .zip(previous.config())
            .is_some_and(|(a, b)| a.animations == b.animations)
        {
            self.animation_pool.copy_from(&previous.animation_pool);
        }
        self.building =
            building::Slots::compatible(&previous.building, previous.config(), self.config());
        self.cloak.clone_from(&previous.cloak);
        self.state_tints.clone_from(&previous.state_tints);
        self.debris.copy_transients(&previous.debris);
        self.effects.clone_from(&previous.effects);
        self.emitters = emitters::Emitters::compatible(&previous.emitters, self.config());
        self.smudges.copy_from(&previous.smudges);
    }

    pub fn observe_cloak(&mut self, frame: &RenderFramePacket, host: &crate::session::SessionHost) {
        self.cloak
            .observe(frame, self.assets.as_ref().map(|(config, _)| config), host);
        self.state_tints
            .observe(frame, self.assets.as_ref().map(|(config, _)| config), host);
    }

    pub fn apply_cloak(&self, sprites: &mut SpriteScene, frame: u64, alpha: f32) {
        self.cloak.apply(sprites, frame, alpha);
        self.state_tints.apply(sprites);
    }

    #[cfg(test)]
    pub fn update(
        &mut self,
        frame: &RenderFramePacket,
        cues: &[Cue],
        visual_alpha: &[Option<i64>],
    ) -> Result<usize, VisualError> {
        self.update_with_terrain(frame, cues, visual_alpha, None, None)
    }

    pub fn update_with_terrain(
        &mut self,
        frame: &RenderFramePacket,
        cues: &[Cue],
        visual_alpha: &[Option<i64>],
        terrain: Option<&TerrainIndex>,
        host: Option<&crate::session::SessionHost>,
    ) -> Result<usize, VisualError> {
        if self.infantry_water.is_none()
            && let Some(host) = host
        {
            let needed = self
                .assets
                .as_ref()
                .is_some_and(|(config, _)| config.needs_infantry_water());
            self.infantry_water = Some(infantry::WaterIndex::new(host, needed));
        }
        let now = frame.frame;
        if let Some((config, _)) = &self.assets {
            self.voxel_tracker.observe(config, frame, cues);
        }
        self.effects.retain(|effect| effect.opacity(now) > 0.0);
        self.debris.retain_at(now);
        self.smudges.retain_at(now);
        self.animation
            .begin(now, self.assets.as_ref().map(|(config, _)| config));
        self.building.begin();
        let mut dropped = 0;
        if let Some((config, _)) = &self.assets {
            for cue in cues {
                let death_on_map = matches!(cue.kind, CueKind::EntityDestroyed { pose: Some(pose), .. }
                    if self.in_map(pose.position));
                dropped += self.animation.capture(
                    config,
                    cue,
                    now,
                    death_on_map,
                    host,
                    self.infantry_water.as_ref(),
                );
            }
        }

        self.sprites.instances.clear();
        self.body_samples.clear();
        self.air_shadow_samples.clear();
        self.marker_samples.clear();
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
            let position = [
                resource.x as f32 + 0.5,
                resource.y as f32 + 0.5,
                f32::from(resource.height) * (13.0 / 32.0) + 0.01,
            ];
            if let Some(shadow) = visual.as_ref().and_then(|visual| visual.shadow.as_ref()) {
                self.sprites.instances.push(SpriteInstance {
                    entity: Handle(u64::MAX),
                    frame: std::sync::Arc::clone(shadow),
                    position,
                    opacity: 1.0,
                    tint: [1.0; 3],
                    lighting: [1.0; 4],
                    primary: false,
                    pickable: false,
                    pick_through: true,
                });
            }
            self.sprites.instances.push(SpriteInstance {
                entity: Handle(u64::MAX),
                frame: visual.map_or_else(
                    || self.markers.resource(resource.resource, stage),
                    |value| value.frame,
                ),
                position,
                opacity: 1.0,
                tint: [1.0; 3],
                lighting: [1.0; 4],
                primary: false,
                pickable: false,
                pick_through: true,
            });
        }
        self.animation.index_targets(frame);
        let connected = self
            .assets
            .as_ref()
            .map(|(config, _)| connectivity::Index::new(config, frame));
        if let Some((config, assets)) = &mut self.assets {
            self.animation
                .append_deaths(config, assets, &mut self.sprites, now)?;
        }
        self.emitters.begin_observation();
        for (entity_index, entity) in frame.entities.iter().enumerate() {
            let position = world(Point {
                x: entity.x,
                y: entity.y,
                z: entity.z,
            });
            let ramp = terrain.and_then(|terrain| {
                terrain.ramp(position[0].floor() as i32, position[1].floor() as i32)
            });
            if let Some((config, assets)) = &mut self.assets
                && let Some(def) = config.definition(entity.template_id)
                && assets.has_template(entity.template_id)
            {
                let sprite = self.animation.sample(config, *entity, now);
                let entity = &sprite.entity;
                if !config.emitters(entity.template_id).is_empty() {
                    self.emitters.record_pose(entity);
                }
                let started = sprite.firing_since;
                let moving = sprite.moving_since;
                let layers = config.layers(entity.template_id);
                let selection = config.has_stateful_layers(entity.template_id).then(|| {
                    self.building
                        .select(layers, entity, host, now, started, moving)
                });
                let pose = connected
                    .as_ref()
                    .and_then(|index| index.pose(config, entity))
                    .unwrap_or_else(|| {
                        infantry::pose(
                            host,
                            self.infantry_water.as_ref(),
                            def,
                            entity,
                            now,
                            started,
                            moving,
                        )
                    });
                let alternate = def
                    .voxel_parts
                    .alternate_tag
                    .is_some_and(|tag| observe::has_tag(host, entity, tag));
                let (resolved, pose, body_layer) = if let Some((selection, index)) = selection
                    .as_ref()
                    .and_then(|selection| selection.replacement.map(|index| (selection, index)))
                {
                    let pose = selection.poses[index].expect("selected replacement");
                    (
                        assets.resolve_layer_on_ramp(config, entity, index, pose, ramp)?,
                        pose,
                        Some(index),
                    )
                } else {
                    (
                        assets.resolve_frame_with_voxel(
                            config,
                            entity,
                            pose,
                            ramp,
                            alternate,
                            self.voxel_tracker
                                .overrides(def, entity, entity.facing, None, 1.0),
                        )?,
                        pose,
                        None,
                    )
                };
                for (index, layer) in layers.iter().enumerate().filter(|(_, layer)| {
                    layer.behind && (!entity.blueprint_pending || layer.show_blueprint)
                }) {
                    if selection.as_ref().is_some_and(|selection| {
                        selection.replacement == Some(index) || selection.poses[index].is_none()
                    }) {
                        continue;
                    }
                    if !assets.has_layer(entity.template_id, index)
                        || (layer.state.sync_body
                            && !assets.has_sync_frame(
                                entity.template_id,
                                index,
                                resolved.frame_index,
                                layer.visual.shadow,
                            ))
                    {
                        continue;
                    }
                    let layer_pose = if layer.state.sync_body {
                        VisualPose::Frame {
                            index: resolved.frame_index,
                        }
                    } else {
                        selection.as_ref().map_or_else(
                            || layer.pose_with_motion(now, started, moving),
                            |selection| selection.poses[index].expect("selected layer pose"),
                        )
                    };
                    let resolved =
                        assets.resolve_layer_on_ramp(config, entity, index, layer_pose, ramp)?;
                    let shadow_index = shadow::append(
                        &mut self.sprites,
                        entity,
                        sprite.layer_anchor(layer, now, position),
                        &resolved,
                        terrain,
                        host.and_then(|host| host.projectile_altitude(entity.handle)),
                    );
                    if entity.layer == engine_render_proto::Layer::Air
                        && let Some(index) = shadow_index
                    {
                        let p = self.sprites.instances[index].position;
                        self.air_shadow_samples
                            .push((index, (p[0].floor() as i32, p[1].floor() as i32)));
                    }
                    if let Some(previous) = if layer.turret_facing {
                        sprite
                            .previous_turret_facing
                            .filter(|&old| Some(old) != entity.turret_facing)
                    } else {
                        sprite
                            .previous_body_facing
                            .filter(|&old| old != entity.facing)
                    }
                    .or_else(|| {
                        (layer.turret_facing
                            && layer
                                .visual
                                .voxel_pose
                                .is_some_and(|settings| settings.turret_offset != [0; 3])
                            && sprite
                                .previous_body_facing
                                .is_some_and(|old| old != entity.facing))
                        .then_some(entity.turret_facing.unwrap_or(entity.facing))
                    }) {
                        if let Some(shadow_index) = shadow_index {
                            self.body_samples.push(subframe::Sample {
                                index: shadow_index,
                                entity: *entity,
                                previous,
                                previous_body: sprite.previous_body_facing,
                                pose: layer_pose,
                                layer: Some(index),
                                turret: layer.turret_facing,
                                shadow: true,
                                ramp,
                                alternate: false,
                            });
                        }
                        self.body_samples.push(subframe::Sample {
                            index: self.sprites.instances.len(),
                            entity: *entity,
                            previous,
                            previous_body: sprite.previous_body_facing,
                            pose: layer_pose,
                            layer: Some(index),
                            turret: layer.turret_facing,
                            shadow: false,
                            ramp,
                            alternate: false,
                        });
                    }
                    self.sprites.instances.push(SpriteInstance {
                        entity: entity.handle,
                        frame: resolved.frame,
                        position: sprite.layer_anchor(layer, now, position),
                        opacity: resolved.opacity,
                        tint: [1.0; 3],
                        lighting: [1.0; 4],
                        primary: false,
                        pickable: def.pickable && layer.pickable,
                        pick_through: def.pick_through,
                    });
                }
                let shadow_index = shadow::append(
                    &mut self.sprites,
                    entity,
                    position,
                    &resolved,
                    terrain,
                    host.and_then(|host| host.projectile_altitude(entity.handle)),
                );
                if entity.layer == engine_render_proto::Layer::Air
                    && let Some(index) = shadow_index
                {
                    let p = self.sprites.instances[index].position;
                    self.air_shadow_samples
                        .push((index, (p[0].floor() as i32, p[1].floor() as i32)));
                }
                if let Some(previous) = sprite
                    .previous_body_facing
                    .filter(|&old| old != entity.facing)
                    .or_else(|| {
                        def.voxel_pose
                            .is_some_and(|settings| settings.velocity && settings.slerp)
                            .then(|| self.voxel_tracker.orientation(entity.handle, 1.0))
                            .flatten()
                            .map(|_| entity.facing)
                    })
                {
                    if let Some(index) = shadow_index {
                        self.body_samples.push(subframe::Sample {
                            index,
                            entity: *entity,
                            previous,
                            previous_body: sprite.previous_body_facing,
                            pose,
                            layer: body_layer,
                            turret: false,
                            shadow: true,
                            ramp,
                            alternate,
                        });
                    }
                    self.body_samples.push(subframe::Sample {
                        index: self.sprites.instances.len(),
                        entity: *entity,
                        previous,
                        previous_body: sprite.previous_body_facing,
                        pose,
                        layer: body_layer,
                        turret: false,
                        shadow: false,
                        ramp,
                        alternate,
                    });
                }
                self.sprites.instances.push(SpriteInstance {
                    entity: entity.handle,
                    frame: resolved.frame,
                    position,
                    opacity: resolved.opacity,
                    tint: [1.0; 3],
                    lighting: [1.0; 4],
                    primary: true,
                    pickable: def.pickable,
                    pick_through: def.pick_through,
                });
                for (index, layer) in layers.iter().enumerate().filter(|(_, layer)| {
                    !layer.behind && (!entity.blueprint_pending || layer.show_blueprint)
                }) {
                    if selection.as_ref().is_some_and(|selection| {
                        selection.replacement == Some(index) || selection.poses[index].is_none()
                    }) {
                        continue;
                    }
                    if !assets.has_layer(entity.template_id, index)
                        || (layer.state.sync_body
                            && !assets.has_sync_frame(
                                entity.template_id,
                                index,
                                resolved.frame_index,
                                layer.visual.shadow,
                            ))
                    {
                        continue;
                    }
                    let layer_pose = if layer.state.sync_body {
                        VisualPose::Frame {
                            index: resolved.frame_index,
                        }
                    } else {
                        selection.as_ref().map_or_else(
                            || layer.pose_with_motion(now, started, moving),
                            |selection| selection.poses[index].expect("selected layer pose"),
                        )
                    };
                    let resolved =
                        assets.resolve_layer_on_ramp(config, entity, index, layer_pose, ramp)?;
                    let shadow_index = shadow::append(
                        &mut self.sprites,
                        entity,
                        sprite.layer_anchor(layer, now, position),
                        &resolved,
                        terrain,
                        host.and_then(|host| host.projectile_altitude(entity.handle)),
                    );
                    if entity.layer == engine_render_proto::Layer::Air
                        && let Some(index) = shadow_index
                    {
                        let p = self.sprites.instances[index].position;
                        self.air_shadow_samples
                            .push((index, (p[0].floor() as i32, p[1].floor() as i32)));
                    }
                    if let Some(previous) = if layer.turret_facing {
                        sprite
                            .previous_turret_facing
                            .filter(|&old| Some(old) != entity.turret_facing)
                    } else {
                        sprite
                            .previous_body_facing
                            .filter(|&old| old != entity.facing)
                    }
                    .or_else(|| {
                        (layer.turret_facing
                            && layer
                                .visual
                                .voxel_pose
                                .is_some_and(|settings| settings.turret_offset != [0; 3])
                            && sprite
                                .previous_body_facing
                                .is_some_and(|old| old != entity.facing))
                        .then_some(entity.turret_facing.unwrap_or(entity.facing))
                    }) {
                        if let Some(shadow_index) = shadow_index {
                            self.body_samples.push(subframe::Sample {
                                index: shadow_index,
                                entity: *entity,
                                previous,
                                previous_body: sprite.previous_body_facing,
                                pose: layer_pose,
                                layer: Some(index),
                                turret: layer.turret_facing,
                                shadow: true,
                                ramp,
                                alternate: false,
                            });
                        }
                        self.body_samples.push(subframe::Sample {
                            index: self.sprites.instances.len(),
                            entity: *entity,
                            previous,
                            previous_body: sprite.previous_body_facing,
                            pose: layer_pose,
                            layer: Some(index),
                            turret: layer.turret_facing,
                            shadow: false,
                            ramp,
                            alternate: false,
                        });
                    }
                    self.sprites.instances.push(SpriteInstance {
                        entity: entity.handle,
                        frame: resolved.frame,
                        position: sprite.layer_anchor(layer, now, position),
                        opacity: resolved.opacity,
                        tint: [1.0; 3],
                        lighting: [1.0; 4],
                        primary: false,
                        pickable: def.pickable && layer.pickable,
                        pick_through: def.pick_through,
                    });
                }
                self.authored_sprites += 1;
                continue;
            } else {
                if !entity.blueprint_pending {
                    self.marker_samples
                        .push((self.sprites.instances.len(), entity_index));
                }
                let frame = if entity.blueprint_pending {
                    self.markers.blueprint()
                } else {
                    self.markers.frame(entity.facing, entity.house)
                };
                let policy = self
                    .assets
                    .as_ref()
                    .and_then(|(config, _)| config.definition(entity.template_id));
                self.sprites.instances.push(SpriteInstance {
                    entity: entity.handle,
                    frame,
                    position,
                    opacity: marker_opacity(entity, visual_alpha),
                    tint: [1.0; 3],
                    lighting: [1.0; 4],
                    primary: true,
                    pickable: policy.is_none_or(|def| def.pickable),
                    pick_through: policy.is_some_and(|def| def.pick_through),
                });
            }
        }
        self.building.finish();
        self.animation.finish(now);
        let muzzles: BTreeMap<_, _> =
            self.assets
                .as_ref()
                .filter(|(config, _)| {
                    config.animations.bindings.iter().any(|binding| {
                        binding.trigger == crate::visuals::AnimationTrigger::WeaponFired
                    })
                })
                .map(|(config, _)| {
                    cues.iter()
                        .filter_map(|cue| {
                            let facing = self.animation.muzzle_facing(config, cue, now);
                            config
                                .muzzle_facing(&cue.kind, facing)
                                .map(|point| ((cue.frame, cue.sequence), point))
                        })
                        .collect()
                })
                .unwrap_or_default();
        if let Some((config, assets)) = &mut self.assets {
            dropped += self.animation_pool.update(
                config,
                assets,
                &mut self.sprites,
                animation_pool::Input {
                    frame,
                    cues,
                    muzzles: &muzzles,
                    bounds: self.bounds,
                },
            )?;
        }
        dropped += self.apply_cue_effects(cues, now);
        dropped += self.emitters.update(
            emitters::Observation {
                frame,
                config: self.assets.as_ref().map(|(config, _)| config),
                assets: self.assets.as_ref().map(|(_, assets)| assets),
                host,
                terrain,
                alpha: visual_alpha,
            },
            &mut self.effects,
            MAX_ACTIVE_EFFECTS.saturating_sub(self.debris.count()),
        );
        if let Some((config, assets)) = &mut self.assets {
            self.debris.append(
                config,
                assets,
                &mut self.sprites,
                extended::DrawContext {
                    bounds: self.bounds,
                    frame: now,
                    terrain,
                    host,
                },
            )?;
        }
        Ok(dropped)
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
mod tests;
