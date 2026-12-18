// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Waypoint guidance over a shared vector body.
use super::*;
use crate::vector_body::{GroundContactPolicy, VectorControl, VectorUpdate};

impl Sim {
    pub(crate) fn advance_held_air_timeout(
        &mut self,
        entity: SlotHandle,
        body: &mut VectorBody,
        selected: engine_schema::LocomotorId,
    ) {
        let Some(lifetime) = self
            .rules
            .locomotors
            .get(selected.0 as usize)
            .and_then(|profile| profile.vector_motion.as_ref())
            .and_then(|profile| profile.lifetime)
        else {
            return;
        };
        if body.timed_out {
            return;
        }
        body.age = body.age.saturating_add(1);
        body.timed_out = body.age >= lifetime;
        if let Some(stored) = self.entities.vector_bodies.get_mut(entity.slot) {
            *stored = *body;
        }
        if body.timed_out {
            self.queue_airborne_event(entity, 2, None);
        }
    }

    pub(crate) fn prepare_waypoint_vector(
        &mut self,
        entity: SlotHandle,
        body: &mut VectorBody,
        old: SpatialPose,
        selected: engine_schema::LocomotorId,
        preserve_velocity: bool,
        work: (&mut usize, &mut bool),
    ) -> Option<VectorControl> {
        if body.timed_out || self.air_event_pending(entity, 3) || self.air_event_pending(entity, 1)
        {
            return None;
        }
        let Some(profile) = self
            .rules
            .locomotors
            .get(selected.0 as usize)
            .filter(|profile| valid_controlled_profile(profile))
        else {
            self.record_air_profile_problem(entity);
            return None;
        };
        let VectorGuidance::Waypoints(mut waypoints) = body.guidance else {
            return None;
        };
        let mut params = VectorParams::from_locomotor(profile);
        let motion = profile.vector_motion.as_ref()?;
        let landable_by = (body.ground_contact == GroundContactPolicy::LandToGrid
            && params.preferred_height == 0)
            .then_some(entity);
        let support = match self.support_below(old, work.0, landable_by) {
            Ok(value) => value,
            Err(()) => {
                *work.1 = true;
                return None;
            }
        };
        // Do not sink through an occupied upper deck to find a cheaper floor.
        // While the lease is unavailable keep hovering, then retry from above.
        if motion.lands_when_idle()
            && waypoints.head >= waypoints.len
            && !waypoints.route
            && !body.blocked
            && self.force_attack_target(entity).is_none()
            && body.service.is_none()
            && support.is_some_and(|(node, z)| {
                old.z > z && self.landing_on_node(entity, node, None).is_some()
            })
        {
            body.ground_contact = GroundContactPolicy::LandToGrid;
            params.preferred_height = 0;
        }
        let ground = support
            .map(|(_, z)| z)
            .or_else(|| self.terrain_z(old.position))
            .unwrap_or(SimFixed::from_bits(0))
            .to_bits();
        params.preferred_height = params.preferred_height.saturating_add(ground);
        params.homing_altitude = params.homing_altitude.saturating_add(ground);
        if body.blocked && params.lift_rate > 0 && params.preferred_height > ground {
            body.blocked = false;
            body.landing_cell = None;
        }
        // A failed landing remains a stable air-layer terminal until an
        // authored status restores lift (or another rule removes it).
        if body.blocked {
            self.advance_held_air_timeout(entity, body, selected);
            return None;
        }
        body.age = body.age.saturating_add(1);
        let mut vector = VectorState::from_pose(old, body.motion);
        let destination =
            (waypoints.head < waypoints.len).then(|| waypoints.points[waypoints.head as usize]);
        let goal =
            destination.or_else(|| (motion.circling_radius > 0).then_some(waypoints.holding));
        let mut target = if let Some(pose) = goal.and_then(|cell| self.ground_pose_at_cell(cell)) {
            let base = if self.map.as_ref().is_some_and(|map| map.has_topology()) {
                let at_goal = SpatialPose {
                    position: pose.position,
                    ..old
                };
                match self.support_height_below(at_goal, work.0, landable_by) {
                    Ok(value) => value.unwrap_or(pose.z),
                    Err(()) => {
                        *work.1 = true;
                        return None;
                    }
                }
            } else {
                pose.z
            };
            Some(Vector3 {
                x: pose.position.x.to_bits(),
                y: pose.position.y.to_bits(),
                z: base.to_bits().saturating_add(motion.preferred_height),
            })
        } else {
            None
        };
        if target.is_none() && params.min_speed == 0 && !preserve_velocity {
            vector.velocity.x = 0;
            vector.velocity.y = 0;
        }
        if let Some(aim) = target {
            if body.service.is_none()
                && destination.is_some()
                && motion.flight.guidance == engine_schema::FlightGuidance::Course
            {
                target = Some(course_target(
                    &motion.flight,
                    waypoints.holding,
                    aim,
                    vector,
                    &mut params,
                    &mut waypoints.approach_retry,
                    self.map
                        .as_ref()
                        .and_then(|map| map.bounds())
                        .expect("validated air map"),
                ));
            } else if destination.is_none() && motion.circling_radius > 0 {
                let radius = motion.circling_radius;
                let dx = i128::from(vector.position.x) - i128::from(aim.x);
                let dy = i128::from(vector.position.y) - i128::from(aim.y);
                if dx.abs().max(dy.abs()) <= i128::from(radius) {
                    let radial = vector_motion::direction(aim, vector.position);
                    let tangent = if radial.x == 0 && radial.y == 0 {
                        Vector3 {
                            x: 0,
                            y: 1_i64 << 32,
                            z: 0,
                        }
                    } else {
                        Vector3 {
                            x: radial.y.saturating_neg(),
                            y: radial.x,
                            z: 0,
                        }
                    };
                    target = Some(Vector3 {
                        x: aim.x.saturating_add(
                            ((i128::from(tangent.x) * i128::from(radius)) >> 32) as i64,
                        ),
                        y: aim.y.saturating_add(
                            ((i128::from(tangent.y) * i128::from(radius)) >> 32) as i64,
                        ),
                        z: aim.z,
                    });
                }
            }
        }
        if params.min_speed > 0
            && let Some(bounds) = self.map.as_ref().and_then(|map| map.bounds())
        {
            let radius = super::course::boundary_margin(params.min_speed, params.turn_rate);
            let min_x = i128::from(bounds.min().x) * i128::from(ONE);
            let min_y = i128::from(bounds.min().y) * i128::from(ONE);
            let max_x = min_x + bounds.width() as i128 * i128::from(ONE);
            let max_y = min_y + bounds.height() as i128 * i128::from(ONE);
            let x = i128::from(vector.position.x);
            let y = i128::from(vector.position.y);
            let margin_x = radius.min(((max_x - min_x) / 2 - i128::from(ONE / 2)).max(0));
            let margin_y = radius.min(((max_y - min_y) / 2 - i128::from(ONE / 2)).max(0));
            let outside_turn = (x < min_x + margin_x && vector.velocity.x < 0)
                || (x > max_x - margin_x && vector.velocity.x > 0)
                || (y < min_y + margin_y && vector.velocity.y < 0)
                || (y > max_y - margin_y && vector.velocity.y > 0);
            if outside_turn {
                let center = |low: i128, high: i128| {
                    ((low + high) / 2).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
                };
                target = Some(Vector3 {
                    x: center(min_x, max_x),
                    y: center(min_y, max_y),
                    z: params.preferred_height,
                });
                params.speed = params.min_speed;
            }
        }
        if target.is_some() {
            params.homing = true;
            params.homing_delay = 0;
            params.homing_altitude_enabled = false;
        }
        body.guidance = VectorGuidance::Waypoints(waypoints);
        let control = VectorControl {
            vector,
            params: Some(params),
            target,
            profile: selected,
            ignore: None,
            sweep: true,
            spawn: false,
        };
        if let Some(lease) = body.service {
            self.service_control(entity, lease, control)
        } else {
            Some(control)
        }
    }

    pub(crate) fn ground_vector_boundary(&self, update: &mut VectorUpdate) -> bool {
        if !matches!(update.body.guidance, VectorGuidance::Waypoints(_)) {
            return false;
        }
        let selected = self
            .vector_controller(update.entity, &update.body)
            .map(|controller| controller.vector())
            .unwrap_or(update.body.profile);
        let Some(profile) = self
            .rules
            .locomotors
            .get(selected.0 as usize)
            .and_then(|profile| profile.vector_motion.as_ref())
        else {
            return false;
        };
        let Some(bounds) = self.map.as_ref().and_then(|map| map.bounds()) else {
            update.pose = update.old;
            update.boundary = true;
            return true;
        };
        if profile.min_speed > 0 {
            let radius = super::course::boundary_margin(
                profile.min_speed,
                vector_motion::turn_gain(profile.turn_rate),
            );
            let span = (bounds.width().min(bounds.height()) as i128) * i128::from(ONE);
            if radius * 2 > span {
                update.boundary = true;
            }
        }
        if bounds.index(update.pose.position.cell_floor()).is_none() {
            update.pose = update.old;
            update.boundary = true;
            return true;
        }
        false
    }
}
