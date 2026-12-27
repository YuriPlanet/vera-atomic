// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::events::{Bucket, Event};
use crate::vector_body::{VectorControl, VectorUpdate};
use crate::vector_motion::{Vector3, VectorState};

// Separate per-body samples. Tick zero is reserved for the lifetime draw.
// Deferring a proposal or changing the worker count cannot consume a sample.
fn motion_sample(entity: SlotHandle, age: u32) -> u64 {
    let id = (u64::from(entity.slot) << 32) | u64::from(entity.generation);
    engine_math::mix_u64(engine_math::mix_u64(id) ^ u64::from(age))
}

fn perturb_horizontal(
    velocity: &mut Vector3,
    drift: engine_schema::Drift,
    limit: i64,
    sample: u64,
) {
    if sample >> 32 >= drift.chance as u64 {
        return;
    }
    let draw = sample as u32 % 6;
    let axis = if draw < 3 {
        &mut velocity.x
    } else {
        &mut velocity.y
    };
    let impulse = (i64::from(draw % 3) - 1) * drift.step;
    *axis = axis.saturating_add(impulse).clamp(-limit, limit);
}

impl Sim {
    /// Prepare one projectile from the common frame snapshot. Returns `None`
    /// when a bounded tracking-permission query has no budget; the projectile
    /// keeps its complete pre-step state and defers to a later frame.
    pub(crate) fn prepare_point_guidance(
        &self,
        entity: SlotHandle,
        body: &mut VectorBody,
        old: SpatialPose,
        budget: &mut usize,
    ) -> Option<VectorControl> {
        let spawn = body.launcher.is_some() && !body.spawned;
        body.spawned |= spawn;
        let context = body.launcher;
        if !body.terminal {
            body.age = body.age.saturating_add(1);
        }
        let locomotor = &self.rules.locomotors[body.profile.0 as usize];
        if !body.terminal
            && let VectorGuidance::TrackEntity(point) = &mut body.guidance
            && let Some(handle) = point.target
        {
            let expire_on_loss = locomotor.vector_motion.as_ref().is_some_and(|v| {
                matches!(
                    v.tracking,
                    engine_schema::Tracking::Intercept {
                        expire_on_loss: true,
                        ..
                    }
                )
            });
            if self.spatial_pose_slot(handle).is_none() {
                // Never bind to the new occupant of a stale generation.
                point.target = None;
                if expire_on_loss {
                    body.timed_out = true;
                }
            } else {
                let house = context
                    .map(|launch| launch.caster_house)
                    .or_else(|| self.owner_slot(entity));
                let permitted = match house {
                    Some(house) => match self.tracking_permitted_slot(house, handle, budget) {
                        Ok(value) => value,
                        Err(()) => return None,
                    },
                    None => false,
                };
                if !permitted {
                    // Actual detection loss clears the entity association and
                    // freezes the last authorised point, height and scatter.
                    point.target = None;
                } else if let Some(target) = self.spatial_pose_slot(handle) {
                    point.aim = Position {
                        x: SimFixed::from_bits(math::offset(
                            target.position.x.to_bits(),
                            point.scatter_x,
                        )),
                        y: SimFixed::from_bits(math::offset(
                            target.position.y.to_bits(),
                            point.scatter_y,
                        )),
                    };
                    (point.aim_z, point.aim_surface) = self.projectile_aim(target, point.aim);
                } else {
                    point.target = None;
                    if expire_on_loss {
                        body.timed_out = true;
                    }
                }
            }
        }
        let point = body.point_guidance().expect("projectile point guidance");
        let target = Some(vector(point.aim, point.aim_z));
        if let Some(launch) = context
            && let Some(platform) = launch.source
            && let Some(profile) = locomotor.vector_motion.as_ref()
            && let Some((_, frames)) = profile.launch.hold
            && body.age <= u32::from(frames)
        {
            let mut state = VectorState::from_pose(old, body.motion);
            if let Some(source) = self
                .spatial_pose_slot(platform)
                .filter(|_| self.owner_slot(platform) == Some(launch.caster_house))
            {
                let offset = profile.muzzle_offset(launch.burst_index);
                let facing = self.facing_slot(platform).unwrap_or(0);
                let axis = self
                    .entities
                    .aim_axes
                    .get(platform.slot)
                    .and_then(|a| a.facing)
                    .unwrap_or(facing);
                state.position = projectile_origin(
                    source,
                    point.aim,
                    offset,
                    profile.launch_pivot,
                    facing,
                    Some(axis),
                );
                if let Some(a) = profile.launch.ascent {
                    let elapsed = body.age.saturating_sub(u32::from(a.wait));
                    if a.raise_rate != 0 {
                        let rise = i128::from(a.raise_rate) * i128::from(elapsed);
                        let z = i128::from(state.position.z) + rise;
                        state.position.z =
                            z.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
                    }
                    let pitch = a.rest
                        + (a.pitch - a.rest) * i64::from(elapsed) / i64::from(frames - a.wait);
                    let flat = vector_motion::facing_vector(axis);
                    state.facing = vector_motion::incline(flat, pitch);
                }
                if let Some(l) = body.launcher.as_mut() {
                    l.origin_z = source.z;
                }
            } else {
                body.timed_out = true;
            }
            return Some(VectorControl {
                vector: state,
                params: None,
                target,
                profile: body.profile,
                ignore: Some(platform),
                sweep: false,
                spawn,
            });
        }
        let params = if body.terminal || body.timed_out {
            None
        } else {
            let mut params = VectorParams::from_locomotor(locomotor);
            if let Some(a) = &mut params.ascent {
                a.height = a.height.saturating_add(
                    self.terrain_z(old.position)
                        .map_or(context.map_or(0, |l| l.origin_z.to_bits()), |h| h.to_bits()),
                );
                if a.descent == engine_schema::Descent::Blend {
                    let capture = !body.motion.homing_active && old.z.to_bits() >= a.height;
                    let point = body
                        .point_guidance_mut()
                        .expect("projectile point guidance");
                    if capture {
                        point.blend_span = vector_motion::planar_distance(
                            vector(old.position, old.z),
                            vector(point.aim, point.aim_z),
                        );
                    }
                    params.blend_span = point.blend_span;
                }
            }
            if params.homing_altitude > 0 {
                params.homing_altitude = params
                    .homing_altitude
                    .saturating_add(context.map_or(old.z, |launch| launch.origin_z).to_bits());
            }
            if params.lift_rate > 0 {
                params.preferred_height = params.preferred_height.saturating_add(
                    self.support_height_below(old, budget)
                        .ok()?
                        .or_else(|| self.terrain_z(old.position))
                        .unwrap_or(SimFixed::from_bits(0))
                        .to_bits(),
                );
            }
            Some(params)
        };
        let mut state = VectorState::from_pose(old, body.motion);
        let drift = locomotor.vector_motion.as_ref().and_then(|p| p.drift);
        if let (Some(params), Some(drift)) = (&params, drift)
            && body.age.is_multiple_of(u32::from(drift.interval))
        {
            perturb_horizontal(
                &mut state.velocity,
                drift,
                params.speed_per_tick,
                motion_sample(entity, body.age),
            );
        }
        Some(VectorControl {
            vector: state,
            params,
            // Free drift has no destination. Crossing the spawn point is not an impact.
            target: target.filter(|_| drift.is_none()),
            profile: body.profile,
            ignore: context.and_then(|launch| launch.source),
            sweep: !(body.terminal || body.timed_out),
            spawn,
        })
    }

    /// Sample both paths from the same step. Collision sweeps have priority;
    /// a near miss bursts where the projectile is, never at an old aim point.
    pub(crate) fn classify_intercept(&self, previous: VectorBody, update: &mut VectorUpdate) {
        let VectorGuidance::TrackEntity(point) = update.body.guidance else {
            return;
        };
        if update.body.terminal
            || update.body.timed_out
            || update.deferred
            || update.hit.is_some()
            || update.reached
        {
            return;
        }
        let Some(profile) = self.rules.locomotors[update.body.profile.0 as usize]
            .vector_motion
            .as_ref()
        else {
            return;
        };
        let engine_schema::Tracking::Intercept {
            radius,
            pass_radius,
            delay,
            ..
        } = profile.tracking
        else {
            return;
        };
        if point.aim_surface.is_some() && update.body.age <= u32::from(delay) {
            return;
        }
        let Some(old) = previous.point_guidance() else {
            return;
        };
        let start = vector(update.old.position, update.old.z);
        let end = vector(update.pose.position, update.pose.z);
        let before = vector(old.aim, old.aim_z);
        let now = vector(point.aim, point.aim_z);
        let near = radius > 0 && vector_motion::passes_within(start, end, before, now, radius);
        let passed = pass_radius > 0
            && vector_motion::separating(start, end, before, now)
            && vector_motion::passes_within(start, end, before, now, pass_radius);
        if near || passed {
            update.reached = true;
            update.hit_contact = None;
            if !near {
                update.hit = Some((update.pose, None, update.pose.position.cell_floor()));
            }
        }
    }

    /// Finish one published proposal, then enqueue its notifications.
    pub(crate) fn finish_vector_impact(&mut self, mut update: VectorUpdate) {
        let entity = update.entity;
        let mut body = update.body;
        let context = body.launcher;
        // Physical contacts win. A normal arrival can have no sweep hit
        // (terrain clearance or proximity). Snapshot its guided support
        // now, never from the victim's later location or an air burst.
        let hit_contact = update.hit_contact.or_else(|| {
            if update.hit.is_some() || !update.reached || update.deferred {
                return None;
            }
            let point = body.point_guidance()?;
            let node = engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(point.aim_surface?),
                cell: point.aim.cell_floor(),
            };
            let contact = SurfaceTarget {
                node,
                position: point.aim,
            };
            self.surface_target_pose(contact)?;
            Some(contact)
        });
        let event = |bucket, target, target_cell, target_surface| Event {
            bucket: Some(bucket),
            subject: SlotTarget::Entity(entity),
            source: context.and_then(|launch| launch.source),
            caster_house: context.map(|launch| launch.caster_house),
            target,
            target_cell,
            target_surface,
            depth: 0,
            sequence_parent: None,
        };
        if !update.deferred
            && !body.terminal
            && let Some((link, delay)) = self.rules.locomotors[body.profile.0 as usize]
                .vector_motion
                .as_ref()
                .and_then(|v| v.launch.hold)
            && body.age == u32::from(delay)
        {
            if !body.timed_out && update.hit.is_none() {
                self.observe_launch(entity, body);
            }
            self.detach_launch_link(entity, link);
        }
        let profile = self.rules.locomotors[body.profile.0 as usize]
            .vector_motion
            .as_ref()
            .expect("projectile profile");
        let lifetime = profile.lifetime.map(|min| {
            if body.age < min {
                return min;
            }
            profile.lifetime_max.map_or(min, |max| {
                let width = u64::from(u32::from(max) + 1 - min);
                min + (motion_sample(entity, 0) % width) as u32
            })
        });
        let expired = !update.deferred
            && !body.terminal
            && !update.reached
            && update.hit.is_none()
            && (body.timed_out || lifetime.is_some_and(|n| body.age >= n));
        let mut bounced = false;
        if !update.deferred
            && !body.terminal
            && !expired
            && body.bounces_left > 0
            && let Some((hit_pose, target, cell)) = update.hit
            && let Some(profile) = self.rules.locomotors[body.profile.0 as usize]
                .vector_motion
                .as_ref()
        {
            let target_pose = target.and_then(|target| self.spatial_pose_slot(target));
            let normal = bounce_normal(update.old, target_pose, cell);
            if let Some(velocity) = bounce_velocity(
                body.motion.velocity,
                normal,
                profile.bounce_restitution,
                profile.bounce_loss,
                profile.bounce_min_speed,
            ) {
                body.motion.velocity = velocity;
                body.bounces_left -= 1;
                let nudged = nudge_from_contact(hit_pose, normal);
                update.pose = nudged;
                update.hit = None;
                self.commit_spatial_pose(entity, nudged);
                bounced = true;
            }
        }
        let arrived = !update.deferred
            && !body.terminal
            && !bounced
            && (update.reached || update.hit.is_some());
        if let Some((pose, target, cell)) = update.hit {
            if let Some(point) = body.point_guidance_mut() {
                point.aim = pose.position;
                point.aim_z = pose.z;
            }
            body.impact_target = target;
            body.impact_cell = Some(cell);
        }
        let expired = expired
            || (!update.deferred
                && !body.terminal
                && !bounced
                && !arrived
                && (body.timed_out || lifetime.is_some_and(|n| body.age >= n)));
        body.terminal |= arrived || expired;
        let point = body.point_guidance().copied();
        *self
            .entities
            .vector_bodies
            .get_mut(entity.slot)
            .expect("published body") = body;
        // Preserve the selected layer for downstream point effects. A removed
        // support must not silently redirect an in-flight payload to ground.
        let aim_surface = point.filter(|p| p.target.is_none()).and_then(|p| {
            Some(SurfaceTarget {
                node: engine_map::SurfaceNode {
                    surface: engine_map::SurfaceId(p.aim_surface?),
                    cell: p.aim.cell_floor(),
                },
                position: p.aim,
            })
        });
        if update.spawn {
            self.queue_vector_event(
                body.phase,
                self.frame,
                event(
                    Bucket::Spawn,
                    point.and_then(|point| point.target),
                    point
                        .filter(|point| point.target.is_none())
                        .map(|point| point.aim.cell_floor()),
                    aim_surface,
                ),
            );
        }
        if arrived {
            self.queue_vector_event(
                body.phase,
                self.frame,
                event(Bucket::ReachTarget, None, None, hit_contact),
            );
        } else if expired {
            self.queue_vector_event(
                body.phase,
                self.frame,
                event(
                    Bucket::MotionTimeout,
                    point.and_then(|point| point.target),
                    point
                        .filter(|point| point.target.is_none())
                        .map(|point| point.aim.cell_floor()),
                    aim_surface,
                ),
            );
        }
    }

    /// Resolve a reach root after earlier roots, even if its dispatch is deferred.
    pub(crate) fn prepare_reach_notification(
        &mut self,
        entity: SlotHandle,
        event: &mut Event,
    ) -> bool {
        if !self.is_alive_slot(entity) {
            return false;
        }
        let Some(body) = self.entities.vector_bodies.get(entity.slot).copied() else {
            return false;
        };
        let point = body.point_guidance();
        let impact_target = if body.impact_cell.is_some() {
            body.impact_target
        } else {
            point.and_then(|point| {
                point.target.filter(|&target| {
                    self.spatial_pose_slot(target).is_some_and(|pose| {
                        pose.position.cell_floor() == point.aim.cell_floor()
                            && match point.aim_surface {
                                Some(id) => {
                                    pose.layer == Layer::Ground
                                        && pose.surface_id == id
                                        && (id == 0 || event.target_surface.is_some())
                                }
                                None => pose.layer == Layer::Air && pose.z == point.aim_z,
                            }
                    })
                })
            })
        };
        event.target = impact_target;
        event.target_cell = body.impact_cell.or_else(|| {
            point
                .filter(|point| point.target.is_none())
                .map(|point| point.aim.cell_floor())
        });
        self.entities
            .vector_bodies
            .get_mut(entity.slot)
            .expect("live body")
            .impact_target = impact_target;
        if body.launcher.is_some() && self.presentation.is_some() {
            // The flight pose must still match the projectile's destruction cue.
            // Snapshot contact terrain at the actual support, not the victim's
            // position or the surface under the last airborne sample.
            let pose = self
                .spatial_pose_slot(entity)
                .expect("live projectile pose");
            let contact_land = event
                .target_surface
                .and_then(|hit| self.surface_land(hit.node));
            self.record_presentation(PresentationEvent::ProjectileArrived {
                contact_land,
                projectile: self.registry.id(entity).expect("live projectile"),
                template: self.entities.templates[entity.slot as usize],
                pose,
                target: impact_target.and_then(|target| self.registry.id(target)),
            });
        }
        true
    }
}

fn bounce_normal(
    old: SpatialPose,
    target_pose: Option<SpatialPose>,
    cell: CellCoord,
) -> (i8, i8, i8) {
    let axis = |dx: i128, dy: i128| -> (i8, i8, i8) {
        if dx == 0 && dy == 0 {
            return (0, 0, 1);
        }
        if dx.unsigned_abs() >= dy.unsigned_abs() {
            (if dx > 0 { 1 } else { -1 }, 0, 0)
        } else {
            (0, if dy > 0 { 1 } else { -1 }, 0)
        }
    };
    if let Some(target) = target_pose {
        let dx = i128::from(old.position.x.to_bits()) - i128::from(target.position.x.to_bits());
        let dy = i128::from(old.position.y.to_bits()) - i128::from(target.position.y.to_bits());
        if dx != 0 || dy != 0 {
            return axis(dx, dy);
        }
    }
    let old_cell = old.position.cell_floor();
    axis(
        i128::from(old_cell.x) - i128::from(cell.x),
        i128::from(old_cell.y) - i128::from(cell.y),
    )
}

fn nudge_from_contact(pose: SpatialPose, normal: (i8, i8, i8)) -> SpatialPose {
    let step = 1_i64 << 20;
    let mut nudged = pose;
    match normal {
        (x, 0, 0) => {
            nudged.position.x =
                SimFixed::from_bits(nudged.position.x.to_bits().saturating_add(x as i64 * step));
        }
        (0, y, 0) => {
            nudged.position.y =
                SimFixed::from_bits(nudged.position.y.to_bits().saturating_add(y as i64 * step));
        }
        (0, 0, z) => {
            nudged.z = SimFixed::from_bits(nudged.z.to_bits().saturating_add(z as i64 * step));
        }
        _ => {}
    }
    nudged
}

fn bounce_velocity(
    velocity: Vector3,
    normal: (i8, i8, i8),
    restitution: i64,
    loss: i64,
    min_speed: i64,
) -> Option<Vector3> {
    let speed = crate::vector_motion::magnitude(velocity);
    if speed <= 0 {
        return None;
    }
    let mut reflected = velocity;
    if normal.0 != 0 {
        reflected.x = reflected.x.saturating_neg();
    }
    if normal.1 != 0 {
        reflected.y = reflected.y.saturating_neg();
    }
    if normal.2 != 0 {
        reflected.z = reflected.z.saturating_neg();
    }
    let scaled = i64::try_from((i128::from(speed) * i128::from(restitution)) >> 32).ok()?;
    let desired = scaled.saturating_sub(loss);
    if desired <= 0 || desired < min_speed {
        return None;
    }
    let factor = i64::try_from((i128::from(desired) << 32) / i128::from(speed)).ok()?;
    Some(crate::vector_motion::scale(reflected, factor))
}
