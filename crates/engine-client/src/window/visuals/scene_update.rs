// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Assemble observed entities and visual effects into a scene.
use super::*;
mod observation;
mod resources;

impl SceneVisuals {
    pub fn update_with_terrain(
        &mut self,
        frame: &RenderFramePacket,
        cues: &[Cue],
        visual_alpha: &[Option<i64>],
        terrain: Option<&TerrainIndex>,
        host: Option<&crate::session::SessionHost>,
    ) -> Result<usize, VisualError> {
        let fresh = self.unseen_cues(frame, cues);
        let original = fresh.as_ref();
        self.begin_observation(frame, original, host);
        let now = frame.frame;
        let visible = self.effect_cues(original);
        let cues = visible.as_ref();
        #[cfg(test)]
        self.begin_audit(frame, host, cues);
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
        if self
            .building
            .observe_cues(self.assets.as_ref().map(|(config, _)| config), frame, cues)
        {
            self.building.observe_notices(frame, host);
        }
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
        self.frame_beams.clear();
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
            self.map_overlay_cache.as_mut(),
            frame.fog.as_ref(),
            &mut self.sprites,
            host,
            #[cfg(test)]
            self.assets
                .as_ref()
                .map(|(config, _)| config)
                .zip(self.audit.as_mut()),
        );
        self.body_samples.clear();
        self.air_shadow_samples.clear();
        self.marker_samples.clear();
        self.authored_sprites = 0;
        self.fog_memory.begin(frame);
        self.fog_memory.append(&mut self.sprites);
        let surface_styles = self.assets.as_ref().map(|(cfg, _)| &cfg.environment);
        self.environment.begin(host, surface_styles);

        self.append_resources(frame, terrain)?;
        dropped +=
            self.animation
                .index_targets(frame, host, self.assets.as_ref().map(|(cfg, _)| cfg));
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
                cfg.hidden_body.get(entity.template_id as usize) == Some(&true)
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
            let id = entity.template_id as usize;
            if let Some(&Some(beam)) = self.config().and_then(|cfg| cfg.static_beams.get(id)) {
                if self.frame_beams.len() < MAX_ACTIVE_EFFECTS && !entity.blueprint_pending {
                    let [from, to] = beam.ends.map(|offset| {
                        std::array::from_fn(|i| position[i] + f32::from(offset[i]) / 256.)
                    });
                    self.frame_beams
                        .push(((from, to).into(), beam.style, entity.handle.0));
                } else if !entity.blueprint_pending {
                    dropped += 1;
                }
                self.hidden_entities.insert(entity.handle);
                continue;
            }
            let x = entity.x.div_euclid(1_i64 << 32) as i32;
            let y = entity.y.div_euclid(1_i64 << 32) as i32;
            // An owned unit may be observed even if it grants no sight.
            let ignore_fog = frame.fog.as_ref().is_some_and(|f| {
                entity.identity.controlled_by(f.observer)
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
                // Visual template substitution does not authorize queries into the original actor.
                let host = host.filter(|_| entity.identity.identified());
                let band = depth_bias::band(entity, Some(def), terrain);
                if let Some(style) = def.wake
                    && let Some((clip, origin)) =
                        self.wake.track(entity, host, position, now, style)
                {
                    dropped += self
                        .animation_pool
                        .emit(clip, now, origin, entity.handle.0 as u32);
                }
                let mut sprite = self.animation.sample(config, *entity, now, host);
                let playback = self.state_tints.playback(&mut sprite, now);
                let draw_frame = playback.frame;
                let entity = &sprite.entity;
                if sprite.entered_tags != 0 {
                    let (lost, flash) = self.animation_pool.enter_tags(
                        config,
                        sprite.entered_tags,
                        now,
                        entity,
                        position,
                    );
                    dropped += lost;
                    self.flashes.start(entity, now, flash);
                }
                if !def.charge_arcs.is_empty()
                    && !entity.blueprint_pending
                    && let Some(sim) = host.map(|h| h.sim()).filter(|s| s.frame() == now)
                {
                    dropped +=
                        cue_effects::arcs::sample(&mut self.frame_beams, config, def, entity, sim);
                }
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
                let projectile_altitude =
                    host.and_then(|host| host.projectile_altitude(entity.handle));
                let receiver = if entity.layer == engine_render_proto::Layer::Air {
                    terrain.and_then(|t| {
                        shadow::receiver(
                            entity,
                            t,
                            host.filter(|_| projectile_altitude.is_none()),
                            frame.fog.as_ref(),
                        )
                    })
                } else {
                    None
                };
                let height_above_ground =
                    receiver.map(|z| ((position[2] - z) * 256.).round() as u32);
                let body_rock = sprite.rock.map(|(_, current)| current);
                if !config.periodic_emitters(entity.template_id).is_empty() {
                    self.emitters.record_pose(entity);
                }
                let started = sprite.firing_since;
                let moving = sprite.moving_since;
                let layers = config.layers(entity.template_id);
                let selection = config.has_stateful_layers(entity.template_id).then(|| {
                    self.building
                        .select(layers, entity, host, draw_frame, started, moving)
                });
                let pose = self
                    .connections
                    .pose(config, entity)
                    .or_else(|| {
                        self.building.notice_pose(
                            def,
                            entity,
                            selection.as_ref().and_then(|s| s.replacement),
                            layers,
                            draw_frame,
                        )
                    })
                    .or(sprite.reaction)
                    .unwrap_or_else(|| {
                        infantry::pose(
                            host,
                            self.infantry_water.as_ref(),
                            def,
                            entity,
                            draw_frame,
                            started,
                            if def.airborne_motion && height_above_ground.is_some_and(|h| h > 0) {
                                // One phase for climb, forward flight and hover. Movement
                                // changes must not restart the rotor or move its shadow.
                                Some(0)
                            } else {
                                moving
                            },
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
                            ground_pose::with_ground(
                                Default::default(),
                                ground_slope,
                                body_rock,
                                height_above_ground,
                            ),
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
                                height_above_ground,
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
                            || layer.pose_with_motion(draw_frame, started, moving),
                            |selection| selection.poses[index].expect("selected layer pose"),
                        )
                    };
                    let resolved = assets.resolve_layer_with_voxel(
                        config,
                        entity,
                        index,
                        layer_pose,
                        ramp,
                        ground_pose::with_ground(
                            Default::default(),
                            ground_slope,
                            body_rock,
                            height_above_ground,
                        ),
                    )?;
                    let position = selection
                        .as_ref()
                        .map_or(position, |s| s.origin(layers, index, position));
                    let shadow_index = shadow::append_on_receiver(
                        &mut self.sprites,
                        entity,
                        sprite.layer_anchor(layer, draw_frame, position),
                        &resolved,
                        receiver,
                        projectile_altitude,
                    );
                    if entity.layer == engine_render_proto::Layer::Air
                        && let Some(index) = shadow_index
                    {
                        self.air_shadow_samples.push(subframe::AirShadow {
                            index,
                            entity_index,
                            cell: (x, y),
                            projectile: projectile_altitude.is_some(),
                        });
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
                    })
                    .or_else(|| {
                        (shadow_index.is_some()
                            && receiver.is_some()
                            && layer.visual.shadow_scale.is_some())
                        .then_some(if layer.turret_facing {
                            entity.turret_facing.unwrap_or(entity.facing)
                        } else {
                            entity.facing
                        })
                    }) {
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
                            shadow_index,
                            height_above_ground,
                            ramp,
                            alternate: false,
                        });
                    }
                    self.sprites.instances.push(SpriteInstance {
                        entity: entity.handle,
                        frame: resolved.frame,
                        position: lifted(sprite.layer_anchor(layer, draw_frame, position)),
                        opacity: resolved.opacity * playback.opacity(&layer.visual),
                        tint: [1.0; 3],
                        lighting: [1.0; 4],
                        primary: false,
                        pickable: def.pickable && layer.pickable,
                        pick_through: def.pick_through,
                        band,
                        depth_offset,
                        color_mask: [0; 3],
                        ignore_fog,
                    });
                    #[cfg(test)]
                    if let (Some(audit), Some(host)) = (&mut self.audit, host) {
                        audit.sprite(
                            config,
                            host.sim(),
                            entity,
                            Some(layer),
                            layer_pose,
                            self.sprites.instances.last().unwrap(),
                        );
                    }
                }
                let shadow_index = shadow::append_on_receiver(
                    &mut self.sprites,
                    entity,
                    position,
                    &resolved,
                    receiver,
                    projectile_altitude,
                );
                if entity.layer == engine_render_proto::Layer::Air
                    && let Some(index) = shadow_index
                {
                    self.air_shadow_samples.push(subframe::AirShadow {
                        index,
                        entity_index,
                        cell: (x, y),
                        projectile: projectile_altitude.is_some(),
                    });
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
                    .or_else(|| {
                        (shadow_index.is_some() && receiver.is_some() && def.shadow_scale.is_some())
                            .then_some(entity.facing)
                    })
                {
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
                        shadow_index,
                        height_above_ground,
                        ramp,
                        alternate,
                    });
                }
                self.sprites.instances.push(SpriteInstance {
                    entity: entity.handle,
                    frame: resolved.frame,
                    position: lifted(position),
                    opacity: resolved.opacity
                        * playback.opacity(body_layer.map_or(def, |i| &layers[i].visual)),
                    tint: [1.0; 3],
                    lighting: [1.0; 4],
                    primary: true,
                    pickable: def.pickable || !entity.identity.identified(),
                    pick_through: def.pick_through,
                    band,
                    depth_offset,
                    color_mask: [0; 3],
                    ignore_fog,
                });
                #[cfg(test)]
                if let (Some(audit), Some(host)) = (&mut self.audit, host) {
                    audit.sprite(
                        config,
                        host.sim(),
                        entity,
                        body_layer.map(|i| &layers[i]),
                        pose,
                        self.sprites.instances.last().unwrap(),
                    );
                }
                if let (Some(seat), Some(host)) = (def.seat, host) {
                    observation::occupied_seat(
                        host,
                        config,
                        &mut assets,
                        &mut self.sprites.instances,
                        entity,
                        seat,
                        draw_frame,
                    )?;
                }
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
                            || layer.pose_with_motion(draw_frame, started, moving),
                            |selection| selection.poses[index].expect("selected layer pose"),
                        )
                    };
                    let resolved = assets.resolve_layer_with_voxel(
                        config,
                        entity,
                        index,
                        layer_pose,
                        ramp,
                        ground_pose::with_ground(
                            Default::default(),
                            ground_slope,
                            body_rock,
                            height_above_ground,
                        ),
                    )?;
                    let position = selection
                        .as_ref()
                        .map_or(position, |s| s.origin(layers, index, position));
                    let shadow_index = shadow::append_on_receiver(
                        &mut self.sprites,
                        entity,
                        sprite.layer_anchor(layer, draw_frame, position),
                        &resolved,
                        receiver,
                        projectile_altitude,
                    );
                    if entity.layer == engine_render_proto::Layer::Air
                        && let Some(index) = shadow_index
                    {
                        self.air_shadow_samples.push(subframe::AirShadow {
                            index,
                            entity_index,
                            cell: (x, y),
                            projectile: projectile_altitude.is_some(),
                        });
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
                    })
                    .or_else(|| {
                        (shadow_index.is_some()
                            && receiver.is_some()
                            && layer.visual.shadow_scale.is_some())
                        .then_some(if layer.turret_facing {
                            entity.turret_facing.unwrap_or(entity.facing)
                        } else {
                            entity.facing
                        })
                    }) {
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
                            shadow_index,
                            height_above_ground,
                            ramp,
                            alternate: false,
                        });
                    }
                    self.sprites.instances.push(SpriteInstance {
                        entity: entity.handle,
                        frame: resolved.frame,
                        position: lifted(sprite.layer_anchor(layer, draw_frame, position)),
                        opacity: resolved.opacity * playback.opacity(&layer.visual),
                        tint: [1.0; 3],
                        lighting: [1.0; 4],
                        primary: false,
                        pickable: def.pickable && layer.pickable,
                        pick_through: def.pick_through,
                        band,
                        depth_offset,
                        color_mask: [0; 3],
                        ignore_fog,
                    });
                    #[cfg(test)]
                    if let (Some(audit), Some(host)) = (&mut self.audit, host) {
                        audit.sprite(
                            config,
                            host.sim(),
                            entity,
                            Some(layer),
                            layer_pose,
                            self.sprites.instances.last().unwrap(),
                        );
                    }
                }
                if def.is_fog_memory_building() {
                    self.fog_memory
                        .observe(frame, entity, &self.sprites.instances[parts_start..]);
                }
                self.authored_sprites += 1;
                continue;
            } else if let Some((config, _)) = &self.assets
                && !config.fallbacks.markers
            {
                let image = config
                    .definition(entity.template_id)
                    .map_or("entity", |def| def.image.as_str());
                return Err(crate::ini::diagnostic(
                    image,
                    "visual asset",
                    0,
                    format!("missing body for entity template {}", entity.template_id),
                ));
            } else {
                self.fallback_marker(
                    entity,
                    entity_index,
                    position,
                    visual_alpha,
                    terrain,
                    ignore_fog,
                );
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
        dropped += self.append_channels(frame);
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
        #[cfg(test)]
        if let (Some(audit), Some((config, _))) = (&mut self.audit, &self.assets) {
            self.animation_pool.audit(audit, config, now);
            audit.refused(dropped);
        }
        Ok(dropped)
    }
}
