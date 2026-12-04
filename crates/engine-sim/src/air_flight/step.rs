// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(crate) fn advance_air_flights<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
        collision_budget: &mut usize,
        collision_exhausted: &mut bool,
    ) {
        if self.entities.air_flights.slots.is_empty() {
            return;
        }
        let mut scratch = std::mem::take(&mut self.air_flight_scratch);
        scratch.updates.clear();
        scratch.boundaries.clear();
        scratch.invalid_profiles.clear();
        scratch.slots.clear();
        for (&slot, flight) in self
            .entities
            .air_flights
            .slots
            .iter()
            .zip(&self.entities.air_flights.values)
        {
            let entity = SlotHandle {
                slot,
                generation: self.entities.generations[slot as usize],
            };
            let profile = self
                .status_locomotor(entity)
                .ok()
                .flatten()
                .unwrap_or(flight.profile);
            let collision = self
                .rules
                .locomotors
                .get(profile.0 as usize)
                .and_then(|p| p.vector_motion.as_ref())
                .is_some_and(|v| v.blocked_by_terrain || !v.blocked_by_tags.is_empty());
            if collision {
                scratch.collision_bits.set(slot as usize, true);
            } else {
                scratch.slots.push(slot);
            }
        }
        let collision_count = scratch.collision_bits.iter_from(0).count();
        if collision_count > 0 {
            let start = scratch
                .collision_bits
                .iter_from(0)
                .nth(self.frame as usize % collision_count)
                .expect("active collision slot");
            scratch.slots.extend(
                scratch
                    .collision_bits
                    .iter_from(start)
                    .chain(
                        scratch
                            .collision_bits
                            .iter_from(0)
                            .take_while(|&slot| slot < start),
                    )
                    .map(|slot| slot as u32),
            );
        }
        for &slot in &scratch.slots {
            scratch.collision_bits.set(slot as usize, false);
        }
        for &slot in &scratch.slots {
            let stored = *self.entities.air_flights.get(slot).expect("active flight");
            let entity = SlotHandle {
                slot,
                generation: self.entities.generations[slot as usize],
            };
            if self.air_event_pending(entity, 3) || self.air_event_pending(entity, 1) {
                continue;
            }
            let mut state = stored;
            if state.halted {
                continue;
            }
            let selected = match self.status_locomotor(entity) {
                Ok(Some(id)) => id,
                Ok(None) => state.profile,
                Err(()) => {
                    scratch.invalid_profiles.push(entity);
                    continue;
                }
            };
            let Some(profile) = self
                .rules
                .locomotors
                .get(selected.0 as usize)
                .filter(|p| valid_controlled_profile(p))
            else {
                scratch.invalid_profiles.push(entity);
                continue;
            };
            let mut params = VectorParams::from_locomotor(profile);
            let old = self.stored_spatial_pose(slot as usize);
            let ground = self
                .terrain_z(old.position)
                .unwrap_or(SimFixed::from_bits(0))
                .to_bits();
            params.preferred_height = params.preferred_height.saturating_add(ground);
            params.homing_altitude = params.homing_altitude.saturating_add(ground);
            state.age = state.age.saturating_add(1);
            if state.blocked && params.lift_rate > 0 && params.preferred_height > ground {
                state.blocked = false;
            }
            // A failed landing remains a stable air-layer terminal until an
            // authored status restores lift (or another rule removes it).
            if state.blocked {
                continue;
            }
            let mut vector = VectorState::from_pose(old, state.motion);
            let destination = (state.head < state.len).then(|| state.points[state.head as usize]);
            let goal = destination.or_else(|| {
                (params.min_speed > 0
                    && profile.vector_motion.as_ref().unwrap().circling_radius > 0)
                    .then_some(state.holding)
            });
            let mut target =
                goal.and_then(|cell| self.ground_pose_at_cell(cell))
                    .map(|pose| Vector3 {
                        x: pose.position.x.to_bits(),
                        y: pose.position.y.to_bits(),
                        z: pose.z.to_bits().saturating_add(
                            profile.vector_motion.as_ref().unwrap().preferred_height,
                        ),
                    });
            if target.is_none() && params.min_speed == 0 {
                vector.velocity.x = 0;
                vector.velocity.y = 0;
            }
            if let Some(aim) = target {
                if destination.is_some() && params.min_speed > 0 {
                    target = Some(course_target(
                        state.holding,
                        aim,
                        vector,
                        &mut params,
                        &mut state.approach_retry,
                        self.map
                            .as_ref()
                            .and_then(|map| map.bounds())
                            .expect("validated air map"),
                    ));
                } else if destination.is_none()
                    && params.min_speed > 0
                    && profile.vector_motion.as_ref().unwrap().circling_radius > 0
                {
                    let radius = profile.vector_motion.as_ref().unwrap().circling_radius;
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
                params.homing = true;
                params.homing_delay = 0;
                params.homing_altitude_enabled = false;
            }
            let mut boundary_reported = false;
            if params.min_speed > 0
                && let Some(bounds) = self.map.as_ref().and_then(|map| map.bounds())
            {
                let radius = if params.turn_rate > 0 {
                    (i128::from(params.min_speed) * i128::from(ONE) / i128::from(params.turn_rate))
                        + i128::from(ONE)
                } else {
                    i128::from(ONE)
                };
                let min_x = i128::from(bounds.min().x) * i128::from(ONE);
                let min_y = i128::from(bounds.min().y) * i128::from(ONE);
                let max_x = min_x + bounds.width() as i128 * i128::from(ONE);
                let max_y = min_y + bounds.height() as i128 * i128::from(ONE);
                if radius * 2 > (max_x - min_x).min(max_y - min_y) {
                    scratch.boundaries.push(entity);
                    boundary_reported = true;
                }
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
                    params.homing = true;
                    params.homing_delay = 0;
                    params.homing_altitude_enabled = false;
                }
            }
            let mut body = vector_body::Body::advance(old, vector, Some(params), target, state.age);
            let arrived = body.reached();
            let (_, motion) = body.proposal();
            state.motion = motion;
            state.facing = vector_motion::vector_facing(state.motion.facing, state.facing);
            let mut pose = SpatialPose {
                layer: Layer::Air,
                surface_id: 0,
                ..body.pose()
            };
            if self
                .map
                .as_ref()
                .and_then(|map| map.bounds())
                .is_none_or(|bounds| bounds.index(pose.position.cell_floor()).is_none())
            {
                if !boundary_reported {
                    scratch.boundaries.push(entity);
                }
                // Hold position in an impossible turn while retaining the
                // bounded steering update. A later valid order can recover.
                scratch.updates.push(Update {
                    entity,
                    state,
                    pose: old,
                    reached: false,
                    contact: false,
                    collision: None,
                    contact_cell: old.position.cell_floor(),
                });
                continue;
            }
            let profile_motion = profile.vector_motion.as_ref().expect("validated flight");
            let mut terrain_contact = None;
            let collision = match body.sweep(
                self,
                pose,
                profile_motion,
                &[entity],
                collision_budget,
                collision_exhausted,
            ) {
                vector_collision::SweepResult::Clear => None,
                vector_collision::SweepResult::Hit {
                    pose: hit,
                    target,
                    cell,
                } => {
                    pose = body.pose();
                    let landing = vector_collision::landed_on_terrain(self, old, hit, cell, target);
                    if landing {
                        terrain_contact = Some(cell);
                        None
                    } else {
                        // The event records the actual collider and cell, but
                        // the movable unit remains on the valid side so a new
                        // reverse order can leave without intersecting it at t=0.
                        pose = old;
                        state.motion.velocity = Vector3::default();
                        state.halted = true;
                        state.head = 0;
                        state.len = 0;
                        state.route = false;
                        Some((target, cell))
                    }
                }
                vector_collision::SweepResult::Exhausted => {
                    continue;
                }
            };
            let reached = collision.is_none()
                && destination.is_some_and(|cell| {
                    if params.min_speed == 0 {
                        arrived
                    } else {
                        pose.position.cell_floor() == cell
                            && (i128::from(pose.z.to_bits()) - i128::from(params.preferred_height))
                                .abs()
                                <= i128::from(params.lift_rate.max(1))
                    }
                });
            let ground_at = self.terrain_z(pose.position);
            let contact = collision.is_none()
                && (terrain_contact.is_some()
                    || ground_at.is_some_and(|z| pose.z <= z && state.motion.velocity.z < 0));
            if reached {
                state.holding = destination.unwrap();
                state.arrived();
            }
            scratch.updates.push(Update {
                entity,
                state,
                pose,
                reached,
                contact,
                collision,
                contact_cell: terrain_contact.unwrap_or_else(|| pose.position.cell_floor()),
            });
        }
        for update in &scratch.updates {
            if let Some(state) = self.entities.air_flights.get_mut(update.entity.slot) {
                *state = update.state;
            }
        }
        for &entity in &scratch.boundaries {
            self.record_air_boundary(entity);
        }
        for &entity in &scratch.invalid_profiles {
            self.record_air_profile_problem(entity);
        }
        for (index, update) in scratch.updates.iter().enumerate() {
            self.commit_spatial_pose(update.entity, update.pose);
            if update.reached || update.contact || update.collision.is_some() {
                scratch.terminals.push((update.entity.slot, index));
            }
        }
        scratch.terminals.sort_unstable();
        for (_, index) in scratch.terminals.drain(..) {
            let update = scratch.updates[index];
            if !self.is_alive_slot(update.entity) {
                continue;
            }
            if let Some((target, cell)) = update.collision {
                self.queue_airborne_hit(update.entity, 3, Some(cell), target);
            } else if update.contact {
                if let Some(cell) = self.air_landing_cell(update.contact_cell) {
                    let pose = self.ground_pose_at_cell(cell).expect("valid landing");
                    self.movement.spawn(update.entity, pose.position);
                    self.movement.set_facing(update.entity, update.state.facing);
                    self.commit_spatial_pose(update.entity, pose);
                    self.entities.air_flights.remove(update.entity.slot);
                    self.queue_airborne_event(update.entity, 0, Some(cell));
                } else if !update.state.blocked {
                    let mut state = update.state;
                    state.blocked = true;
                    state.motion.velocity = Vector3::default();
                    if let Some(ground) = self.terrain_z(update.pose.position) {
                        self.commit_spatial_pose(
                            update.entity,
                            SpatialPose {
                                z: ground,
                                ..update.pose
                            },
                        );
                    }
                    self.entities.air_flights.insert(update.entity.slot, state);
                    self.queue_airborne_event(
                        update.entity,
                        1,
                        Some(update.pose.position.cell_floor()),
                    );
                }
            } else if update.reached {
                self.queue_airborne_event(
                    update.entity,
                    3,
                    Some(update.pose.position.cell_floor()),
                );
            }
        }
        scratch.updates.clear();
        self.air_flight_scratch = scratch;
        self.drain_pending_airborne::<TRACE>(frame_derived, fused);
    }
}
