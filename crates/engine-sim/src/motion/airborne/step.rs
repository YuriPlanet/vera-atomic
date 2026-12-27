// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Ground-contact and inertial guidance policies for vector bodies.
use super::override_transition::VectorController;
use super::*;
use crate::vector_body::{VectorControl, VectorUpdate, WaypointGuidance};

impl Sim {
    pub(crate) fn prepare_ground_vector(
        &mut self,
        entity: SlotHandle,
        body: &mut VectorBody,
        old: SpatialPose,
        work: (&mut usize, &mut bool),
    ) -> Option<VectorControl> {
        let controller = self.vector_controller(entity, body).ok()?;
        let selected = controller.vector();
        if body.halted {
            if matches!(body.guidance, VectorGuidance::Waypoints(_)) {
                self.advance_held_air_timeout(entity, body, selected);
            }
            return None;
        }
        if let VectorController::GroundDescent { ground, .. } = controller {
            return self.prepare_ground_descent(entity, body, old, ground, work);
        }
        let selected_profile = self.rules.locomotors.get(selected.0 as usize)?;
        if !body.explicit
            && selected_profile.mode == Some(engine_schema::LocomotorMode::Flight)
            && !crate::air_flight::valid_controlled_profile(selected_profile)
        {
            self.record_air_profile_problem(entity);
            return None;
        }
        let flight_override = self
            .rules
            .locomotors
            .get(selected.0 as usize)
            .is_some_and(crate::air_flight::valid_controlled_profile);
        let switching_to_waypoints = !body.explicit
            && !body.timed_out
            && flight_override
            && matches!(body.guidance, VectorGuidance::Inertial);
        if switching_to_waypoints {
            body.guidance = VectorGuidance::Waypoints(WaypointGuidance::new(old));
        } else if !body.explicit
            && !flight_override
            && matches!(body.guidance, VectorGuidance::Waypoints(_))
        {
            body.guidance = VectorGuidance::Inertial;
        }
        if matches!(body.guidance, VectorGuidance::Waypoints(_)) {
            if let Some(profile) = self
                .rules
                .locomotors
                .get(selected.0 as usize)
                .and_then(|profile| profile.vector_motion.as_ref())
            {
                body.ground_contact = profile.ground_contact.into();
            }
            return self.prepare_waypoint_vector(
                entity,
                body,
                old,
                selected,
                switching_to_waypoints,
                work,
            );
        }
        if !matches!(body.guidance, VectorGuidance::Inertial) {
            return None;
        }
        let profile = self.rules.locomotors.get(selected.0 as usize)?;
        let motion = profile.vector_motion.as_ref()?;
        let contact: GroundContactPolicy = motion.ground_contact.into();
        let landing_radius = motion.landing_radius;
        let mut params = VectorParams::from_locomotor(profile);
        body.ground_contact = contact;
        if body.blocked && body.ground_contact == GroundContactPolicy::LandToGrid {
            match self.blocked_landing_available(
                entity,
                old,
                body.landing_cell,
                landing_radius,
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
        let base = self.terrain_z(old.position).map_or(0, SimFixed::to_bits);
        params.preferred_height = params.preferred_height.saturating_add(base);
        params.homing_altitude = params.homing_altitude.saturating_add(base);
        if !body.timed_out {
            body.age = body.age.saturating_add(1);
        }
        Some(VectorControl {
            vector: VectorState::from_pose(old, body.motion),
            params: (!body.blocked && !body.timed_out).then_some(params),
            target: None,
            profile: selected,
            ignore: None,
            sweep: true,
            spawn: false,
        })
    }
    fn vector_terrain_contact(&self, update: &VectorUpdate) -> bool {
        if update.support.is_some() {
            return true;
        }
        let Some((pose, target, cell)) = update.hit else {
            return false;
        };
        if vector_collision::landed_on_terrain(self, update.old, pose, cell, target) {
            return true;
        }
        if update.body.ground_contact != GroundContactPolicy::HoverClamp
            || target.is_some()
            || cell != update.old.position.cell_floor()
        {
            return false;
        }
        self.terrain_z(update.old.position)
            .is_some_and(|ground| update.old.z == ground && pose.z == ground)
    }
    pub(crate) fn classify_ground_vector_contact(&self, update: &mut VectorUpdate) {
        let hit_ground = self.vector_terrain_contact(update);

        if update.hit.is_some() && !hit_ground {
            if let VectorGuidance::Waypoints(ref mut waypoints) = update.body.guidance {
                update.pose = update.old;
                update.body.motion.velocity = Vector3::default();
                update.body.halted = true;
                waypoints.clear_orders();
            }
            return;
        }
        if update.body.ground_contact != GroundContactPolicy::HoverClamp {
            return;
        }
        let ground = update
            .support
            .and_then(|node| self.map.as_ref()?.surface_cell(node))
            .map(|terrain| crate::world::entity_view::terrain_height(terrain, update.pose.position))
            .or_else(|| {
                update
                    .hit
                    .and_then(|(_, _, cell)| self.map.as_ref()?.cell(cell))
                    .map(|terrain| {
                        crate::world::entity_view::terrain_height(terrain, update.pose.position)
                    })
            })
            .or_else(|| self.terrain_z(update.pose.position));
        if let Some(z) = ground
            && (hit_ground || update.pose.z < z)
        {
            update.pose.z = z;
            update.body.motion.velocity.z = 0;
        }
    }
    pub(crate) fn finish_ground_vector(&mut self, mut update: VectorUpdate) {
        let entity = update.entity;
        if update.boundary {
            self.record_air_boundary(entity);
        }
        let controlled = matches!(update.body.guidance, VectorGuidance::Waypoints(_));
        let was_blocked = update.body.blocked;
        let controller = self
            .vector_controller(entity, &update.body)
            .unwrap_or(VectorController::Vector(update.body.profile));
        let selected = controller.vector();
        let ground_descent = matches!(controller, VectorController::GroundDescent { .. });
        let timeout = !update.body.timed_out
            && !ground_descent
            && self
                .rules
                .locomotors
                .get(selected.0 as usize)
                .and_then(|profile| profile.vector_motion.as_ref())
                .and_then(|profile| profile.lifetime)
                .is_some_and(|lifetime| update.body.age >= lifetime);
        update.body.timed_out |= timeout;
        if update.boundary_hold {
            if controlled
                && self.rules.locomotors[selected.0 as usize]
                    .vector_motion
                    .as_ref()
                    .is_some_and(|v| v.lifetime.is_some())
            {
                if let Some(body) = self.entities.vector_bodies.get_mut(entity.slot) {
                    *body = update.body;
                }
                if timeout {
                    self.queue_airborne_event(entity, 2, None);
                }
            }
            return;
        }
        let hit_ground = self.vector_terrain_contact(&update);

        let collision = update.hit.filter(|_| !hit_ground);
        if let Some((_, target, cell)) = collision {
            if !controlled && timeout {
                update.body.timed_out = false;
            }
            update.body.motion.velocity = Vector3::default();
            update.body.halted = true;
            if let VectorGuidance::Waypoints(ref mut waypoints) = update.body.guidance {
                waypoints.clear_orders();
                update.pose = update.old;
            }
            if let Some(body) = self.entities.vector_bodies.get_mut(entity.slot) {
                *body = update.body;
            }
            self.queue_airborne_hit(entity, 3, Some(cell), target);
            if timeout && controlled {
                self.queue_airborne_event(entity, 2, None);
            }
            return;
        }
        if hit_ground {
            update.body.landing_cell = update
                .support
                .map(|node| node.cell)
                .or_else(|| update.hit.map(|(_, _, cell)| cell));
        }
        let ground = update
            .support
            .and_then(|node| self.map.as_ref()?.surface_cell(node))
            .map(|terrain| crate::world::entity_view::terrain_height(terrain, update.pose.position))
            .or_else(|| {
                update
                    .body
                    .landing_cell
                    .and_then(|cell| self.map.as_ref()?.cell(cell))
                    .map(|terrain| {
                        crate::world::entity_view::terrain_height(terrain, update.pose.position)
                    })
            })
            .or_else(|| self.terrain_z(update.pose.position));
        let contact = if update.body.ground_contact == GroundContactPolicy::HoverClamp {
            hit_ground || ground.is_some_and(|z| update.pose.z < z)
        } else if controlled {
            hit_ground
                || ground.is_some_and(|z| update.pose.z <= z && update.body.motion.velocity.z < 0)
        } else {
            update.body.landing_cell.is_some()
                || update.body.blocked
                || ground.is_none_or(|z| update.pose.z <= z)
        };
        if contact && update.body.landing_cell.is_none() {
            update.body.landing_cell = Some(update.pose.position.cell_floor());
        }
        if contact
            && ground_descent
            && let Some(target) = self.desired_facing(entity)
            && update.body.ground_facing != target
        {
            update.body.motion.velocity = Vector3::default();
            if let Some(z) = ground {
                update.pose.z = z;
            }
            self.commit_spatial_pose(entity, update.pose);
            if let Some(body) = self.entities.vector_bodies.get_mut(entity.slot) {
                *body = update.body;
            }
            return;
        }
        if controlled {
            update.body.ground_facing =
                vector_motion::vector_facing(update.body.motion.facing, update.body.ground_facing);
        }
        let mut reached_waypoint = false;
        if controlled {
            let selected_profile = self
                .rules
                .locomotors
                .get(selected.0 as usize)
                .and_then(|p| p.vector_motion.as_ref());
            if let (Some(profile), VectorGuidance::Waypoints(waypoints)) =
                (selected_profile, &mut update.body.guidance)
            {
                let destination = (waypoints.head < waypoints.len)
                    .then(|| waypoints.points[waypoints.head as usize]);
                let reached = destination.is_some_and(|cell| {
                    if profile.min_speed_per_tick == 0 {
                        update.reached
                    } else {
                        let preferred = update.desired_altitude.unwrap_or_else(|| {
                            self.terrain_z(update.old.position)
                                .unwrap_or(SimFixed::from_bits(0))
                                .to_bits()
                                .saturating_add(profile.preferred_height)
                        });
                        let crossed =
                            if profile.flight.guidance == engine_schema::FlightGuidance::Course {
                                let xy = |p: Position| Vector3 {
                                    x: p.x.to_bits(),
                                    y: p.y.to_bits(),
                                    z: 0,
                                };
                                let goal = xy(Position::at_cell_center(cell));
                                vector_motion::passes_within(
                                    xy(update.old.position),
                                    xy(update.pose.position),
                                    goal,
                                    goal,
                                    profile.flight.approach_tolerance,
                                )
                            } else {
                                false
                            };
                        (update.pose.position.cell_floor() == cell || crossed)
                            && (i128::from(update.pose.z.to_bits()) - i128::from(preferred)).abs()
                                <= i128::from(profile.lift_rate.max(1))
                    }
                });
                if reached && waypoints.contact.is_none() {
                    waypoints.holding = destination.expect("reached waypoint");
                    waypoints.arrived();
                    // Re-enter once per unsuccessful pass, never once per failed pulse.
                    if let Some(mut run) = waypoints.pass
                        && run.remaining > 1
                        && !self.container_children(entity).is_empty()
                    {
                        let next = run.return_edge;
                        run.return_edge = waypoints.holding;
                        run.remaining -= 1;
                        waypoints.pass = Some(run);
                        waypoints.set_order(&[next], false, false, false, update.pose.position);
                    }
                    reached_waypoint = true;
                }
            }
        }
        if contact && update.body.ground_contact == GroundContactPolicy::HoverClamp {
            update.body.motion.velocity.z = 0;
            update.body.landing_cell = None;
            if let Some(body) = self.entities.vector_bodies.get_mut(entity.slot) {
                *body = update.body;
            }
            if timeout {
                self.queue_airborne_event(entity, 2, None);
            }
            if reached_waypoint {
                self.queue_airborne_event(entity, 3, Some(update.pose.position.cell_floor()));
            }
            return;
        }
        if contact && !was_blocked {
            let center = update
                .body
                .landing_cell
                .expect("contact has a landing cell");
            let ceiling = self
                .map
                .as_ref()
                .is_some_and(|map| map.has_topology())
                .then(|| {
                    if update.support.is_some() {
                        update.pose.z
                    } else {
                        ground
                            .filter(|&z| z <= update.old.z)
                            .unwrap_or(update.pose.z)
                    }
                });
            let landing_radius = self.rules.locomotors[selected.0 as usize]
                .vector_motion
                .as_ref()
                .map_or(0, |motion| motion.landing_radius);
            let landing = if let Some(node) = update.support {
                self.landing_on_node(entity, node, ceiling).or_else(|| {
                    self.landing_cell(
                        entity,
                        node.cell,
                        landing_radius,
                        ceiling,
                        Some(node.surface),
                    )
                })
            } else {
                self.landing_cell(entity, center, landing_radius, ceiling, None)
            };
            if let Some(landing) = landing {
                let pose = landing.pose;
                let cell = landing.node.cell;
                if let Some(lease) = landing.lease {
                    let access = self.ground_access(entity);
                    assert!(
                        self.movement.spawn_with_lease(entity, access, lease),
                        "preflighted landing lease"
                    );
                } else {
                    self.movement.spawn_nonexclusive_surface(
                        entity,
                        pose.position,
                        landing.node.surface,
                    );
                }
                self.movement.set_facing(entity, update.body.ground_facing);
                self.commit_spatial_pose(entity, pose);
                self.note_cell_contact(entity, cell);
                self.entities.retire_vector_body(entity);
                if update.body.resume_on_landing {
                    self.resume_entity_operations(entity);
                }
                self.queue_landing(entity, landing.node, update.body.order_source, true);
                if timeout && controlled {
                    self.queue_airborne_event(entity, 2, None);
                }
                return;
            }
            if let Some(z) = ground
                && update.support.is_none()
            {
                update.pose.z = z;
                self.commit_spatial_pose(entity, update.pose);
            }
            update.body.motion.velocity = Vector3::default();
            if !update.body.blocked {
                let node = update.support.unwrap_or(engine_map::SurfaceNode {
                    surface: engine_map::SurfaceId(0),
                    cell: center,
                });
                self.queue_landing(entity, node, update.body.order_source, false);
            }
            update.body.blocked = true;
        }
        if reached_waypoint && !contact {
            self.queue_airborne_event(entity, 3, Some(update.pose.position.cell_floor()));
        }
        if let Some(body) = self.entities.vector_bodies.get_mut(entity.slot) {
            *body = update.body;
        }
        if timeout {
            self.queue_airborne_event(entity, 2, None);
        }
    }
}
