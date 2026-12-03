// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Persistent, map-bounded point flight for controllable entities.
use super::*;
use vector_motion::{Vector3, VectorParams, VectorState};
const NO_PATROL: u8 = u8::MAX;
const EMPTY_CELL: CellCoord = CellCoord { x: 0, y: 0 };
const ONE: i64 = 1_i64 << 32;

pub(super) fn valid_controlled_profile(locomotor: &engine_schema::LocomotorDef) -> bool {
    locomotor.mode == Some(engine_schema::LocomotorMode::Flight)
        && vector_motion::valid_locomotor(locomotor)
        && locomotor.vector_motion.as_ref().is_some_and(|v| {
            !v.ballistic_aim
                && v.flight_time == 0
                && v.scatter == 0
                && v.homing_delay == 0
                && v.homing_altitude == 0
                && v.lifetime == 3600
        })
}

// Follow an inbound line through the requested cell rather than orbiting an
// unreachable point inside a fixed-wing unit's minimum turning circle.
fn course_target(
    origin: CellCoord,
    destination: Vector3,
    current: VectorState,
    params: &mut VectorParams,
    retry: &mut bool,
    bounds: engine_map::CellBounds,
) -> Vector3 {
    let start = Position::at_cell_center(origin);
    let from = Vector3 {
        x: start.x.to_bits(),
        y: start.y.to_bits(),
        z: destination.z,
    };
    let mut axis = vector_motion::direction(
        from,
        Vector3 {
            z: from.z,
            ..destination
        },
    );
    if axis.x == 0 && axis.y == 0 {
        axis = Vector3 {
            x: current.facing.x,
            y: current.facing.y,
            z: 0,
        };
        if axis.x == 0 && axis.y == 0 {
            axis.x = ONE;
        }
    }
    let dx = i128::from(current.position.x) - i128::from(from.x);
    let dy = i128::from(current.position.y) - i128::from(from.y);
    let along = (dx * i128::from(axis.x) + dy * i128::from(axis.y)) / i128::from(ONE);
    let lateral = (dx * i128::from(axis.y) - dy * i128::from(axis.x)) / i128::from(ONE);
    let alignment = i128::from(current.facing.x) * i128::from(axis.x)
        + i128::from(current.facing.y) * i128::from(axis.y);
    let radius = if params.turn_rate > 0 {
        (i128::from(params.min_speed) * i128::from(ONE) / i128::from(params.turn_rate))
            .clamp(i128::from(ONE), i128::from(16 * ONE))
    } else {
        i128::from(ONE)
    };
    let goal_along = ((i128::from(destination.x) - i128::from(from.x)) * i128::from(axis.x)
        + (i128::from(destination.y) - i128::from(from.y)) * i128::from(axis.y))
        / i128::from(ONE);
    if along > goal_along + i128::from(ONE) {
        *retry = true;
    }
    if lateral.abs() > i128::from(ONE / 4)
        || alignment < i128::from(ONE) * i128::from(ONE) * 98 / 100
    {
        params.speed = params.min_speed;
    }
    let clamp = |v: i128| v.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
    if *retry {
        // Re-enter a fixed staging area behind the target before another pass.
        // Its clamp is guidance only: no physical position is teleported.
        let low_x = i128::from(bounds.min().x) * i128::from(ONE);
        let low_y = i128::from(bounds.min().y) * i128::from(ONE);
        let high_x = low_x + bounds.width() as i128 * i128::from(ONE);
        let high_y = low_y + bounds.height() as i128 * i128::from(ONE);
        let margin_x = (radius + i128::from(ONE)).min((high_x - low_x) / 2);
        let margin_y = (radius + i128::from(ONE)).min((high_y - low_y) / 2);
        let stage = Vector3 {
            x: clamp(
                (i128::from(destination.x) - 3 * radius * i128::from(axis.x) / i128::from(ONE))
                    .clamp(low_x + margin_x, high_x - margin_x),
            ),
            y: clamp(
                (i128::from(destination.y) - 3 * radius * i128::from(axis.y) / i128::from(ONE))
                    .clamp(low_y + margin_y, high_y - margin_y),
            ),
            z: destination.z,
        };
        let distance = (i128::from(current.position.x) - i128::from(stage.x))
            .abs()
            .max((i128::from(current.position.y) - i128::from(stage.y)).abs());
        if distance <= radius * 2 && alignment > i128::from(ONE) * i128::from(ONE) * 9 / 10 {
            *retry = false;
        } else {
            params.speed = params.min_speed;
            return stage;
        }
    }
    let desired = along.saturating_add(radius * 2);
    Vector3 {
        x: clamp(
            i128::from(from.x)
                + (desired * i128::from(axis.x) - lateral * i128::from(axis.y) * 2)
                    / i128::from(ONE),
        ),
        y: clamp(
            i128::from(from.y)
                + (desired * i128::from(axis.y) + lateral * i128::from(axis.x) * 2)
                    / i128::from(ONE),
        ),
        z: destination.z,
    }
}

#[derive(Clone, Copy)]
pub(super) struct AirFlight {
    pub motion: VectorState,
    pub facing: u16,
    pub profile: engine_schema::LocomotorId,
    pub age: u32,
    pub points: [CellCoord; MAX_WAYPOINTS],
    pub patrol: [u8; MAX_WAYPOINTS],
    pub head: u8,
    pub len: u8,
    pub arrivals: u64,
    pub cycles: u64,
    pub route: bool,
    pub blocked: bool,
    pub halted: bool,
    pub approach_retry: bool,
    pub holding: CellCoord,
}

impl AirFlight {
    pub(super) fn new(
        pose: SpatialPose,
        profile: engine_schema::LocomotorId,
        velocity: Vector3,
    ) -> Self {
        let position = Vector3 {
            x: pose.position.x.to_bits(),
            y: pose.position.y.to_bits(),
            z: pose.z.to_bits(),
        };
        let facing_vector = vector_motion::direction(Vector3::default(), velocity);
        Self {
            motion: VectorState {
                position,
                velocity,
                facing: facing_vector,
                homing_active: false,
            },
            facing: vector_motion::vector_facing(facing_vector, 0),
            profile,
            age: 0,
            points: [EMPTY_CELL; MAX_WAYPOINTS],
            patrol: [NO_PATROL; MAX_WAYPOINTS],
            head: 0,
            len: 0,
            arrivals: 0,
            cycles: 0,
            route: false,
            blocked: false,
            halted: false,
            approach_retry: false,
            holding: pose.position.cell_floor(),
        }
    }
    pub(super) fn remaining(&self) -> usize {
        if self.head >= self.len {
            return 0;
        }
        let first = self.patrol[self.head as usize];
        let begin = if first == NO_PATROL { self.head } else { first };
        usize::from(self.len - begin)
    }
    pub(super) fn set_order(
        &mut self,
        points: &[CellCoord],
        append: bool,
        patrol: bool,
        route: bool,
    ) {
        if !append || self.head >= self.len {
            self.holding = Position {
                x: SimFixed::from_bits(self.motion.position.x),
                y: SimFixed::from_bits(self.motion.position.y),
            }
            .cell_floor();
            self.head = 0;
            self.len = 0;
            self.approach_retry = false;
        } else {
            let kind = self.patrol[self.head as usize];
            let begin = if kind == NO_PATROL { self.head } else { kind };
            for index in begin..self.len {
                let to = (index - begin) as usize;
                self.points[to] = self.points[index as usize];
                self.patrol[to] = if self.patrol[index as usize] == NO_PATROL {
                    NO_PATROL
                } else {
                    self.patrol[index as usize] - begin
                };
            }
            self.head -= begin;
            self.len -= begin;
        }
        let start = self.len;
        for &point in points {
            self.points[self.len as usize] = point;
            self.patrol[self.len as usize] = if patrol { start } else { NO_PATROL };
            self.len += 1;
        }
        self.route = route;
    }
    fn arrived(&mut self) {
        self.approach_retry = false;
        self.arrivals = self.arrivals.saturating_add(1);
        let index = self.head as usize;
        let patrol = self.patrol[index];
        let next = self.head + 1;
        if patrol != NO_PATROL && (next == self.len || self.patrol[next as usize] != patrol) {
            self.cycles = self.cycles.saturating_add(1);
            if next == self.len {
                self.head = patrol;
            } else {
                // A patrol that has completed one cycle yields to appended
                // orders and then returns to the tail without growing storage.
                let old_points = self.points;
                let old_patrol = self.patrol;
                let following = self.len - next;
                let cycle_len = next - patrol;
                for index in next..self.len {
                    let dest = usize::from(index - next);
                    self.points[dest] = old_points[index as usize];
                    self.patrol[dest] = if old_patrol[index as usize] == NO_PATROL {
                        NO_PATROL
                    } else {
                        old_patrol[index as usize] - next
                    };
                }
                for index in 0..cycle_len {
                    let dest = usize::from(following + index);
                    self.points[dest] = old_points[usize::from(patrol + index)];
                    self.patrol[dest] = following;
                }
                self.head = 0;
                self.len = following + cycle_len;
            }
        } else {
            self.head = next;
            if self.head == self.len {
                self.head = 0;
                self.len = 0;
            }
        }
    }
    pub(super) fn hash(&self, h: &mut hash::Fnv) {
        for v in [
            self.motion.position,
            self.motion.velocity,
            self.motion.facing,
        ] {
            h.i64(v.x);
            h.i64(v.y);
            h.i64(v.z);
        }
        h.u8(u8::from(self.motion.homing_active));
        h.u32(u32::from(self.facing));
        h.u32(self.profile.0);
        h.u32(self.age);
        h.u8(self.head);
        h.u8(self.len);
        for index in 0..usize::from(self.len) {
            h.u32(self.points[index].x as u32);
            h.u32(self.points[index].y as u32);
            h.u8(self.patrol[index]);
        }
        h.u64(self.arrivals);
        h.u64(self.cycles);
        h.u8(u8::from(self.route));
        h.u8(u8::from(self.blocked));
        h.u8(u8::from(self.halted));
        h.u8(u8::from(self.approach_retry));
        h.u32(self.holding.x as u32);
        h.u32(self.holding.y as u32);
    }
}

#[derive(Clone, Copy)]
struct Update {
    entity: SlotHandle,
    state: AirFlight,
    pose: SpatialPose,
    reached: bool,
    contact: bool,
    collision: Option<(Option<SlotHandle>, CellCoord)>,
    contact_cell: CellCoord,
}
#[derive(Default)]
pub(super) struct Scratch {
    updates: Vec<Update>,
    terminals: Vec<(u32, usize)>,
    slots: Vec<u32>,
    collision_bits: storage::BitSet,
    boundaries: Vec<SlotHandle>,
    invalid_profiles: Vec<SlotHandle>,
}

impl Sim {
    pub(super) fn template_air_profile(
        &self,
        template: TemplateId,
    ) -> Option<engine_schema::LocomotorId> {
        let id = self.rules.templates().get(template.0 as usize)?.locomotor?;
        let profile = self.rules.locomotors.get(id.0 as usize)?;
        (profile.mode == Some(engine_schema::LocomotorMode::Flight)).then_some(id)
    }
    pub(super) fn air_spawn_pose(
        &self,
        template: TemplateId,
        position: Position,
    ) -> Option<SpatialPose> {
        let id = self.template_air_profile(template)?;
        let profile = self.rules.locomotors[id.0 as usize]
            .vector_motion
            .as_ref()?;
        let ground = self.terrain_z(position)?;
        Some(SpatialPose {
            position,
            z: SimFixed::from_bits(ground.to_bits().saturating_add(profile.preferred_height)),
            layer: Layer::Air,
            surface_id: 0,
        })
    }
    pub(super) fn mount_air_flight(
        &mut self,
        entity: SlotHandle,
        profile: engine_schema::LocomotorId,
        pose: SpatialPose,
    ) {
        let def = self.rules.locomotors[profile.0 as usize]
            .vector_motion
            .as_ref()
            .expect("validated flight");
        let (x, y, z) = def.launch_velocity;
        let mut velocity = Vector3 { x, y, z };
        if def.min_speed > 0 && velocity.x == 0 && velocity.y == 0 {
            velocity.x = def.min_speed;
        }
        self.entities
            .air_flights
            .insert(entity.slot, AirFlight::new(pose, profile, velocity));
    }
    fn air_landing_cell(&self, center: CellCoord) -> Option<CellCoord> {
        let map = self.map.as_deref()?;
        for radius in 0_i32..=4 {
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    if dx.abs().max(dy.abs()) != radius {
                        continue;
                    }
                    let Some((x, y)) = center.x.checked_add(dx).zip(center.y.checked_add(dy))
                    else {
                        continue;
                    };
                    let cell = CellCoord { x, y };
                    if map
                        .cell(cell)
                        .is_some_and(|c| movement::terrain_allows(None, c))
                        && self.movement.cell_available(Some(map), cell)
                    {
                        return Some(cell);
                    }
                }
            }
        }
        None
    }
    pub(super) fn advance_air_flights<const TRACE: bool>(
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
                state.motion.velocity.x = 0;
                state.motion.velocity.y = 0;
            }
            if let Some(aim) = target {
                if destination.is_some() && params.min_speed > 0 {
                    target = Some(course_target(
                        state.holding,
                        aim,
                        state.motion,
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
                    let dx = i128::from(state.motion.position.x) - i128::from(aim.x);
                    let dy = i128::from(state.motion.position.y) - i128::from(aim.y);
                    if dx.abs().max(dy.abs()) <= i128::from(radius) {
                        let radial = vector_motion::direction(aim, state.motion.position);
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
                let x = i128::from(state.motion.position.x);
                let y = i128::from(state.motion.position.y);
                let margin_x = radius.min(((max_x - min_x) / 2 - i128::from(ONE / 2)).max(0));
                let margin_y = radius.min(((max_y - min_y) / 2 - i128::from(ONE / 2)).max(0));
                let outside_turn = (x < min_x + margin_x && state.motion.velocity.x < 0)
                    || (x > max_x - margin_x && state.motion.velocity.x > 0)
                    || (y < min_y + margin_y && state.motion.velocity.y < 0)
                    || (y > max_y - margin_y && state.motion.velocity.y > 0);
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
            let mut arrived = false;
            if !state.blocked {
                let step = vector_motion::step(state.motion, params, target, state.age);
                state.motion = step.state;
                arrived = step.reached;
            }
            state.facing = vector_motion::vector_facing(state.motion.facing, state.facing);
            let mut pose = SpatialPose {
                position: Position {
                    x: SimFixed::from_bits(state.motion.position.x),
                    y: SimFixed::from_bits(state.motion.position.y),
                },
                z: SimFixed::from_bits(state.motion.position.z),
                layer: Layer::Air,
                surface_id: 0,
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
                state.motion.position = stored.motion.position;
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
            let collision = match vector_collision::sweep(
                self,
                old,
                pose,
                &profile_motion.blocked_by_tags,
                profile_motion.blocked_by_terrain,
                &[entity],
                collision_budget,
            ) {
                vector_collision::SweepResult::Clear => None,
                vector_collision::SweepResult::Hit {
                    pose: hit,
                    target,
                    cell,
                } => {
                    pose = hit;
                    state.motion.position = Vector3 {
                        x: hit.position.x.to_bits(),
                        y: hit.position.y.to_bits(),
                        z: hit.z.to_bits(),
                    };
                    let landing = vector_collision::landed_on_terrain(self, old, hit, cell, target);
                    if landing {
                        terrain_contact = Some(cell);
                        None
                    } else {
                        // The event records the actual collider and cell, but
                        // the movable unit remains on the valid side so a new
                        // reverse order can leave without intersecting it at t=0.
                        pose = old;
                        state.motion.position = stored.motion.position;
                        state.motion.velocity = Vector3::default();
                        state.halted = true;
                        state.head = 0;
                        state.len = 0;
                        state.route = false;
                        Some((target, cell))
                    }
                }
                vector_collision::SweepResult::Exhausted => {
                    *collision_exhausted = true;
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
                        state.motion.position.z = ground.to_bits();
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
