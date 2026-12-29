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

    // Explicit orders steer a hovering pursuer only until a matching weapon
    // reaches its contact envelope. Reloading does not change that envelope.
    fn ordered_hover_destination(
        &self,
        entity: SlotHandle,
        origin: SpatialPose,
        target: crate::weapons::ForceTarget,
        budget: &mut usize,
    ) -> Result<Option<CellCoord>, ()> {
        use crate::weapons::ForceTarget;
        if !self.ordered_attack_target_valid(entity, target, budget)?
            || self.force_target_valid(entity, target, budget, true)?
            || !self.force_target_valid(entity, target, budget, false)?
        {
            return Ok(None);
        }
        match target {
            ForceTarget::Entity(id) | ForceTarget::HostileEntity(id) => Ok(self
                .weapon_contact_pose(origin, id, budget)?
                .map(|(_, cell)| cell)),
            ForceTarget::Cell(cell) => Ok(Some(cell)),
            ForceTarget::Surface(surface) => Ok(Some(surface.node.cell)),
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
        let support = match self.support_below(old, work.0) {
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
        } else if body.blocked && body.ground_contact == GroundContactPolicy::LandToGrid {
            match self.blocked_landing_available(
                entity,
                old,
                body.landing_cell,
                motion.landing_radius,
                work.0,
            ) {
                Ok(true) => {
                    body.blocked = false;
                    body.landing_cell = None;
                }
                Ok(false) => {}
                Err(()) => {
                    *work.1 = true;
                    return None;
                }
            }
        }
        // A failed landing keeps waiting at the same physical support without
        // repeating the obstruction event; the next admissible slot retries it.
        if body.blocked {
            self.advance_held_air_timeout(entity, body, selected);
            return None;
        }
        body.age = body.age.saturating_add(1);
        let mut vector = VectorState::from_pose(old, body.motion);
        let mut destination =
            (waypoints.head < waypoints.len).then(|| waypoints.points[waypoints.head as usize]);
        if let Some(contact) = waypoints.contact {
            // The original waypoint stays at the head. Only change this tick's
            // steering objective, and never consume a waypoint on pursuit.
            let pursuit = self.pursues_contact(entity);
            let valid = self.is_alive_slot(contact)
                && self.force_attack_target(entity).is_none()
                && match self.combat_move_target_valid(entity, contact, work.0, !pursuit) {
                    Ok(valid) => valid,
                    Err(()) => {
                        *work.1 = true;
                        return None;
                    }
                };
            if !valid {
                waypoints.contact = None;
            } else if pursuit {
                destination = match self.weapon_contact_pose(old, contact, work.0) {
                    Ok(Some((_, cell))) => Some(cell),
                    Ok(None) => {
                        waypoints.contact = None;
                        destination
                    }
                    Err(()) => {
                        *work.1 = true;
                        return None;
                    }
                };
            } else {
                destination = None;
            }
        }
        if body.service.is_none()
            && waypoints.pass.is_none()
            && params.min_speed_per_tick == 0
            && self.pursues_contact(entity)
            && let Some(order) = self.force_attack_target(entity)
        {
            destination = match self.ordered_hover_destination(entity, old, order, work.0) {
                Ok(goal) => goal,
                Err(()) => {
                    *work.1 = true;
                    return None;
                }
            };
        }
        let goal =
            destination.or_else(|| (motion.circling_radius > 0).then_some(waypoints.holding));
        let mut target = if let Some(pose) = goal.and_then(|cell| self.ground_pose_at_cell(cell)) {
            let base = if self.map.as_ref().is_some_and(|map| map.has_topology()) {
                let at_goal = SpatialPose {
                    position: pose.position,
                    ..old
                };
                match self.support_height_below(at_goal, work.0) {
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
        if target.is_none() && params.min_speed_per_tick == 0 && !preserve_velocity {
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
        if waypoints.pass.is_none()
            && params.min_speed_per_tick > 0
            && let Some(bounds) = self.map.as_ref().and_then(|map| map.bounds())
        {
            let radius =
                super::course::boundary_margin(params.min_speed_per_tick, params.steering_gain);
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
                params.speed_per_tick = params.min_speed_per_tick;
            }
        }
        if params.preferred_height > ground
            && (profile.response.lookahead.is_some()
                || profile.response.departure_fraction.is_some())
        {
            let floor = if let Some(probe) = profile.response.lookahead {
                match self.course_clearance(entity, old, target, probe, work.0) {
                    Ok(z) => z.max(ground),
                    Err(()) => {
                        *work.1 = true;
                        return None;
                    }
                }
            } else {
                ground
            };
            params.preferred_height = floor.saturating_add(motion.preferred_height);
            // Independent vertical control: lift never supplies forward thrust.
            if let Some(aim) = &mut target {
                aim.z = vector.position.z;
                vector.velocity.z = 0;
                vector.facing.z = 0;
                // Only gate takeoff from this support. A ridge or roof in the
                // preview raises the target altitude without braking a cruise.
                if vector.velocity.x == 0
                    && vector.velocity.y == 0
                    && profile.response.departure_fraction.is_some_and(|ratio| {
                        let clearance =
                            (i128::from(motion.preferred_height) * i128::from(ratio)) >> 32;
                        i128::from(vector.position.z) - i128::from(ground) < clearance
                    })
                {
                    target = None;
                    vector.velocity = Vector3::default();
                    params.thrust = 0;
                }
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
        if let Some(binding) = body.service {
            let task = match self.service_task(entity, binding, work.0) {
                Ok(task) => task?,
                Err(()) => {
                    *work.1 = true;
                    return None;
                }
            };
            service_guide(
                &motion.flight,
                task,
                body.service_lease().map(|l| l.host),
                body.ground_facing,
                old.position,
                control,
            )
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
        let Some(locomotor) = self.rules.locomotors.get(selected.0 as usize) else {
            return false;
        };
        let Some(profile) = locomotor.vector_motion.as_ref() else {
            return false;
        };
        let Some(bounds) = self.map.as_ref().and_then(|map| map.bounds()) else {
            update.pose = update.old;
            update.boundary = true;
            return true;
        };
        if profile.min_speed_per_tick > 0 {
            let gain = if locomotor.turn_speed > 0 {
                vector_motion::facing_vector(locomotor.turn_step().min(16384)).y
            } else {
                profile.steering_gain
            };
            let radius = super::course::boundary_margin(profile.min_speed_per_tick, gain);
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
