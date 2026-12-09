// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::events::{Bucket, Event};
use crate::vector_body::{VectorControl, VectorUpdate};
use crate::vector_motion::VectorState;

impl Sim {
    /// Prepare one projectile from the common frame snapshot.
    pub(crate) fn prepare_point_guidance(
        &self,
        _entity: SlotHandle,
        body: &mut VectorBody,
        old: SpatialPose,
    ) -> VectorControl {
        let spawn = body.launcher.is_some() && !body.spawned;
        body.spawned |= spawn;
        let context = body.launcher;
        if !body.terminal {
            body.age = body.age.saturating_add(1);
        }
        if !body.terminal
            && let VectorGuidance::TrackEntity(point) = &mut body.guidance
            && let Some(target) = point
                .target
                .and_then(|target| self.spatial_pose_slot(target))
        {
            point.aim = Position {
                x: SimFixed::from_bits(math::offset(target.position.x.to_bits(), point.scatter_x)),
                y: SimFixed::from_bits(math::offset(target.position.y.to_bits(), point.scatter_y)),
            };
            point.aim_z = self.projectile_aim_z(target, point.aim);
        }
        let point = body.point_guidance().expect("projectile point guidance");
        let target = Some(vector(point.aim, point.aim_z));
        let params = if body.terminal {
            None
        } else {
            let locomotor = &self.rules.locomotors[body.profile.0 as usize];
            let mut params = VectorParams::from_locomotor(locomotor);
            if params.homing_altitude > 0 {
                params.homing_altitude = params
                    .homing_altitude
                    .saturating_add(context.map_or(old.z, |launch| launch.origin_z).to_bits());
            }
            if params.lift_rate > 0 {
                params.preferred_height = params.preferred_height.saturating_add(
                    self.terrain_z(old.position)
                        .unwrap_or(SimFixed::from_bits(0))
                        .to_bits(),
                );
            }
            Some(params)
        };
        VectorControl {
            vector: VectorState::from_pose(old, body.motion),
            params,
            target,
            profile: body.profile,
            ignore: context.map(|launch| launch.source),
            sweep: !body.terminal,
            spawn,
        }
    }

    /// Finish one published proposal, then enqueue its notifications.
    pub(crate) fn finish_vector_impact(&mut self, update: VectorUpdate) {
        let entity = update.entity;
        let mut body = update.body;
        let context = body.launcher;
        let event = |bucket, target, target_cell| Event {
            bucket: Some(bucket),
            subject: SlotTarget::Entity(entity),
            source: context.map(|launch| launch.source),
            caster_house: context.map(|launch| launch.caster_house),
            target,
            target_cell,
            depth: 0,
            sequence_parent: None,
        };
        let arrived =
            !update.deferred && !body.terminal && (update.reached || update.hit.is_some());
        let lifetime = self.rules.locomotors[body.profile.0 as usize]
            .vector_motion
            .as_ref()
            .expect("projectile profile")
            .lifetime;
        let expired = !update.deferred
            && !body.terminal
            && !arrived
            && lifetime.is_some_and(|n| body.age >= n);
        if let Some((pose, target, cell)) = update.hit {
            if let Some(point) = body.point_guidance_mut() {
                point.aim = pose.position;
                point.aim_z = pose.z;
            }
            body.impact_target = target;
            body.impact_cell = Some(cell);
        }
        body.terminal |= arrived || expired;
        let point = body.point_guidance().copied();
        *self
            .entities
            .vector_bodies
            .get_mut(entity.slot)
            .expect("published body") = body;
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
                ),
            );
        }
        if arrived {
            self.queue_vector_event(
                body.phase,
                self.frame,
                event(Bucket::ReachTarget, None, None),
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
                            && (!(point.target_was_air || pose.layer == Layer::Air)
                                || pose.z == point.aim_z)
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
            self.record_presentation(PresentationEvent::ProjectileArrived {
                projectile: self.registry.id(entity).expect("live projectile"),
                template: self.entities.templates[entity.slot as usize],
                pose: self
                    .spatial_pose_slot(entity)
                    .expect("live projectile pose"),
                target: impact_target.and_then(|target| self.registry.id(target)),
            });
        }
        true
    }
}
