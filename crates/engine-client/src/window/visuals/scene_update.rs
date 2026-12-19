// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Assemble observed entities and visual effects into a scene.
use super::*;

impl SceneVisuals {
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
        if let Some((config, assets)) = &mut self.assets {
            assets.observer = frame.observer;
            self.voxel_tracker.observe_frame(config, frame, cues, host);
        }
        let discontinuity = self
            .last_effect_observation
            .is_some_and(|(observer, previous)| observer != frame.observer || now < previous);
        self.last_effect_observation = Some((frame.observer, now));
        if discontinuity {
            self.map_overlay_cache = None;
            self.effects.clear();
            self.emitters = Default::default();
            self.impact.reset();
            self.animation = Default::default();
            self.animation_pool = Default::default();
            self.debris = Default::default();
            self.environment.reset_view();
            self.sinking.reset();
            self.wake.reset();
        } else {
            self.effects.retain(|effect| effect.opacity(now) > 0.0);
        }
        self.observe_gestures(host, frame);
        let original = cues;
        let filtered;
        let cues = if let Some(config) = self.config()
            && cues.iter().any(|c| !config.death_effects.accepts(&c.kind))
        {
            filtered = cues
                .iter()
                .copied()
                .filter(|c| config.death_effects.accepts(&c.kind))
                .collect::<Vec<_>>();
            &filtered[..]
        } else {
            cues
        };
        self.impact.update(
            frame,
            cues,
            self.assets.as_ref().map(|(config, _)| config),
            self.bounds,
        );
        self.debris.retain_at(now);
        self.smudges.retain_at(now);
        self.animation
            .begin(now, self.assets.as_ref().map(|(config, _)| config));
        self.building.begin();
        self.building
            .observe(self.assets.as_ref().map(|(config, _)| config), frame);
        self.building
            .observe_cues(self.assets.as_ref().map(|(config, _)| config), frame, cues);
        self.building
            .index_deliveries(host, frame, self.assets.as_ref().map(|(config, _)| config));
        let mut dropped = self.animation.accept_reactions(&self.impact.feedback);
        if let Some((config, _)) = &self.assets {
            for cue in original {
                let death_on_map = matches!(cue.kind, CueKind::EntityDestroyed { pose: Some(pose), .. }
                    if self.in_map(pose.position));
                if let CueKind::EntityDestroyed {
                    entity,
                    pose: Some(pose),
                    ..
                } = cue.kind
                    && death_on_map
                    && wake::water(host, pose.surface_id, pose.position.x, pose.position.y)
                {
                    self.sinking
                        .observe(config, cue, self.animation.observed_entity(entity), now);
                }
                dropped += self.animation.capture(
                    config,
                    cue,
                    now,
                    death_on_map,
                    host,
                    self.infantry_water.as_ref(),
                );
            }
            self.animation.observe_offset_launches(cues, now);
        }

        self.sprites.instances.clear();
        self.hidden_entities.clear();
        if self.map_overlay_cache.is_none()
            && let Some(terrain) = terrain
        {
            self.map_overlay_cache = Some(map_overlays::build(
                &self.map_overlays,
                self.assets.as_mut(),
                terrain,
                host,
            )?);
        }
        map_overlays::append(
            self.map_overlay_cache.as_deref_mut(),
            frame.fog.as_ref(),
            &mut self.sprites,
            host,
        );
        self.body_samples.clear();
        self.air_shadow_samples.clear();
        self.marker_samples.clear();
        self.authored_sprites = 0;
        self.fog_memory.begin(frame);
        self.fog_memory.append(&mut self.sprites);
        let surface_styles = self.assets.as_ref().map(|(cfg, _)| &cfg.environment);
        self.environment.begin(host, surface_styles);

        for resource in frame
            .resources
            .iter()
            .filter(|resource| {
                frame.fog.as_ref().is_none_or(|fog| {
                    fog.get(resource.x, resource.y) == engine_render_proto::fog::FogCell::Visible
                })
            })
            .chain(self.fog_memory.resources())
        {
            if resource.amount <= 0 || resource.capacity <= 0 {
                continue;
            }
            let stage = ((i128::from(resource.amount.min(resource.capacity)) * 12 - 1)
                / i128::from(resource.capacity)
                + 1) as u8;
            let visual = if let Some((config, assets)) = &mut self.assets {
                let (config, mut assets) = assets.at(config, resource.x, resource.y);
                assets.resolve_resource_at(
                    config,
                    resource.resource,
                    resource.amount,
                    resource.capacity,
                    [resource.x, resource.y],
                    terrain
                        .and_then(|t| t.ramp(resource.x, resource.y))
                        .unwrap_or(0),
                )?
            } else {
                None
            };
            let position = [
                resource.x as f32 + 0.5,
                resource.y as f32 + 0.5,
                f32::from(resource.height) * (13.0 / 32.0),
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
                    band: Default::default(),
                    depth_offset: 0.0,
                    ignore_fog: false,
                });
            }
            let mut sprite = SpriteInstance {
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
                band: Default::default(),
                depth_offset: 0.0,
                ignore_fog: false,
            };
            if let Some(index) = terrain {
                self.depth_support.support_surface(&mut sprite, index);
            }
            self.sprites.instances.push(sprite);
            if let Some((config, assets)) = &mut self.assets
                && let Some((initial, elapsed)) = self.environment.resource(resource, config, now)
            {
                let v = assets.resolve_animation(config, initial.clip, elapsed)?;
                let mut point = position;
                point[2] = terrain
                    .and_then(|t| t.ground_height([point[0], point[1]]))
                    .unwrap_or(position[2]);
                self.sprites.instances.push(SpriteInstance {
                    entity: Handle(u64::MAX),
                    frame: v.frame,
                    position: point,
                    opacity: v.opacity,
                    tint: [1.; 3],
                    lighting: [1.; 4],
                    primary: false,
                    pickable: false,
                    pick_through: true,
                    band: Default::default(),
                    depth_offset: 0.,
                    ignore_fog: false,
                });
            }
        }
        self.animation.index_targets(frame);
        if let Some((config, _)) = &self.assets
            && config.has_connectivity()
        {
            self.connections.update(config, frame);
        }

        if let Some((config, assets)) = &mut self.assets {
            self.animation
                .append_deaths(config, assets, &mut self.sprites, now)?;
        }
        self.emitters.begin_observation();
        for (entity_index, entity) in frame.entities.iter().enumerate() {
            if self.assets.as_ref().is_some_and(|(cfg, _)| {
                cfg.map_only.get(entity.template_id as usize) == Some(&true)
            }) || entity.blueprint_pending
                && self
                    .assets
                    .as_ref()
                    .is_some_and(|(config, _)| config.hides_pending_blueprint(entity.template_id))
            {
                self.hidden_entities.insert(entity.handle);
                continue;
            }
            let exiting = self.building.exit_pose(entity, now);
            let entity = exiting.as_ref().unwrap_or(entity);
            let position = world(Point {
                x: entity.x,
                y: entity.y,
                z: entity.z,
            });
            let x = entity.x.div_euclid(1_i64 << 32) as i32;
            let y = entity.y.div_euclid(1_i64 << 32) as i32;
            // An owned unit may be observed even if it grants no sight.
            let ignore_fog = frame.fog.as_ref().is_some_and(|f| {
                f.observer == entity.house
                    && f.get(x, y) == engine_render_proto::fog::FogCell::Unexplored
            });
            let ramp = if entity.layer == engine_render_proto::Layer::Ground {
                if let Some(host) = host {
                    host.map()
                        .surface_cell(engine_map::SurfaceNode {
                            surface: engine_map::SurfaceId(entity.surface_id),
                            cell: CellCoord { x, y },
                        })
                        .map(|cell| cell.ramp)
                } else if entity.surface_id == 0 {
                    terrain.and_then(|terrain| terrain.ramp(x, y))
                } else {
                    None
                }
            } else {
                terrain.and_then(|terrain| terrain.ramp(x, y))
            };
            if let Some((config, mut assets)) = self.assets.as_mut().map(|(cfg, a)| a.at(cfg, x, y))
                && let Some(def) = config.definition(entity.template_id)
                && assets.has_template(entity.template_id)
            {
                let band = depth_bias::band(entity, def, terrain);
                if let Some(style) = def.wake
                    && let Some((clip, origin)) =
                        self.wake.track(entity, host, position, now, style)
                {
                    dropped += self
                        .animation_pool
                        .emit(clip, now, origin, entity.handle.0 as u32);
                }
                let sprite = self.animation.sample(config, *entity, now, host);
                let entity = &sprite.entity;
                let depth_offset = depth_bias::for_entity(entity, def, host, terrain)
                    + self.building.exit_depth(entity.handle, now);
                let ground_pose = matches!(def.kind, crate::visuals::VisualKind::Vxl { .. })
                    .then(|| {
                        self.ground_poses.observe(
                            entity,
                            now,
                            ramp,
                            host.zip(def.vehicle_motion)
                                .map(|(h, m)| (h.map(), m.ground_sample_radius)),
                        )
                    })
                    .flatten();
                let ground_slope = ground_pose.map(|(_, current)| current);
                let body_rock = sprite.rock.map(|(_, current)| current);
                if !config.periodic_emitters(entity.template_id).is_empty() {
                    self.emitters.record_pose(entity);
                }
                let started = sprite.firing_since;
                let moving = sprite.moving_since;
                let layers = config.layers(entity.template_id);
                let selection = config.has_stateful_layers(entity.template_id).then(|| {
                    self.building
                        .select(layers, entity, host, now, started, moving)
                });
                let pose = self
                    .connections
                    .pose(config, entity)
                    .or(sprite.reaction)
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
                        assets.resolve_layer_with_voxel(
                            config,
                            entity,
                            index,
                            pose,
                            ramp,
                            ground_pose::with_ground(Default::default(), ground_slope, body_rock),
                        )?,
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
                            ground_pose::with_ground(
                                self.voxel_tracker
                                    .overrides(def, entity, entity.facing, None, 1.0),
                                ground_slope,
                                body_rock,
                            ),
                        )?,
                        pose,
                        None,
                    )
                };
                let lift = ground_pose::flotation(entity, frame, host, def);
                let lifted = |[x, y, z]: [f32; 3]| [x, y, z + lift];
                let parts_start = self.sprites.instances.len();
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
                    let resolved = assets.resolve_layer_with_voxel(
                        config,
                        entity,
                        index,
                        layer_pose,
                        ramp,
                        ground_pose::with_ground(Default::default(), ground_slope, body_rock),
                    )?;
                    let position = selection
                        .as_ref()
                        .map_or(position, |s| s.origin(layers, index, position));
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
                    })
                    .or_else(|| {
                        ground_pose
                            .filter(|(previous, current)| previous != current)
                            .or_else(|| {
                                sprite
                                    .rock
                                    .filter(|(previous, current)| previous != current)
                            })
                            .map(|_| {
                                if layer.turret_facing {
                                    entity.turret_facing.unwrap_or(entity.facing)
                                } else {
                                    entity.facing
                                }
                            })
                    }) {
                        if let Some(shadow_index) = shadow_index {
                            self.body_samples.push(subframe::Sample {
                                index: shadow_index,
                                entity: *entity,
                                previous,
                                previous_body: sprite.previous_body_facing,
                                ground_pose,
                                rock: sprite.rock,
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
                            ground_pose,
                            rock: sprite.rock,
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
                        position: lifted(sprite.layer_anchor(layer, now, position)),
                        opacity: resolved.opacity,
                        tint: [1.0; 3],
                        lighting: [1.0; 4],
                        primary: false,
                        pickable: def.pickable && layer.pickable,
                        pick_through: def.pick_through,
                        band,
                        depth_offset,
                        ignore_fog,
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
                            .is_some_and(|settings| settings.tracks_orientation() && settings.slerp)
                            .then(|| self.voxel_tracker.orientation(entity.handle, 1.0))
                            .flatten()
                            .map(|_| entity.facing)
                    })
                    .or_else(|| {
                        ground_pose
                            .filter(|(previous, current)| previous != current)
                            .or_else(|| {
                                sprite
                                    .rock
                                    .filter(|(previous, current)| previous != current)
                            })
                            .map(|_| entity.facing)
                    })
                {
                    if let Some(index) = shadow_index {
                        self.body_samples.push(subframe::Sample {
                            index,
                            entity: *entity,
                            previous,
                            previous_body: sprite.previous_body_facing,
                            ground_pose,
                            rock: sprite.rock,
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
                        ground_pose,
                        rock: sprite.rock,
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
                    position: lifted(position),
                    opacity: resolved.opacity,
                    tint: [1.0; 3],
                    lighting: [1.0; 4],
                    primary: true,
                    pickable: def.pickable,
                    pick_through: def.pick_through,
                    band,
                    depth_offset,
                    ignore_fog,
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
                    let resolved = assets.resolve_layer_with_voxel(
                        config,
                        entity,
                        index,
                        layer_pose,
                        ramp,
                        ground_pose::with_ground(Default::default(), ground_slope, body_rock),
                    )?;
                    let position = selection
                        .as_ref()
                        .map_or(position, |s| s.origin(layers, index, position));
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
                    })
                    .or_else(|| {
                        ground_pose
                            .filter(|(previous, current)| previous != current)
                            .or_else(|| {
                                sprite
                                    .rock
                                    .filter(|(previous, current)| previous != current)
                            })
                            .map(|_| {
                                if layer.turret_facing {
                                    entity.turret_facing.unwrap_or(entity.facing)
                                } else {
                                    entity.facing
                                }
                            })
                    }) {
                        if let Some(shadow_index) = shadow_index {
                            self.body_samples.push(subframe::Sample {
                                index: shadow_index,
                                entity: *entity,
                                previous,
                                previous_body: sprite.previous_body_facing,
                                ground_pose,
                                rock: sprite.rock,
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
                            ground_pose,
                            rock: sprite.rock,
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
                        position: lifted(sprite.layer_anchor(layer, now, position)),
                        opacity: resolved.opacity,
                        tint: [1.0; 3],
                        lighting: [1.0; 4],
                        primary: false,
                        pickable: def.pickable && layer.pickable,
                        pick_through: def.pick_through,
                        band,
                        depth_offset,
                        ignore_fog,
                    });
                }
                if def.is_fog_memory_building() {
                    self.fog_memory
                        .observe(frame, entity, &self.sprites.instances[parts_start..]);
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
                    band: Default::default(),
                    depth_offset: 0.0,
                    ignore_fog,
                });
            }
        }
        self.building.finish();
        self.wake.retain(now);
        if let Some((config, assets)) = &mut self.assets {
            self.sinking
                .append(config, assets, &mut self.sprites, now)?;
        }
        self.environment
            .mark_occupied(frame, &self.hidden_entities, &self.cloak);
        dropped += self.environment.dropped;
        self.ground_poses.retain_frame(now);
        self.animation.finish(now);
        dropped += self.update_transient(frame, cues, visual_alpha, terrain, host)?;
        if let (Some((config, _)), Some(terrain)) = (&self.assets, terrain) {
            shade::apply(&mut self.sprites, frame, config, host.map(|h| h.map()));
            depth_support::apply(
                &mut self.depth_support,
                &mut self.sprites,
                frame,
                config,
                terrain,
                None,
            );
        }
        Ok(dropped)
    }
}
