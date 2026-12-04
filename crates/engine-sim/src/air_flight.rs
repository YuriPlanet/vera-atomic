// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Persistent, map-bounded point flight for controllable entities.
use super::*;
mod course;
mod step;
#[cfg(test)]
mod tests;

use course::course_target;
use vector_motion::{Vector3, VectorKinematics, VectorParams, VectorState};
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

#[derive(Clone, Copy)]
pub(super) struct AirFlight {
    pub motion: VectorKinematics,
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
        let facing_vector = vector_motion::direction(Vector3::default(), velocity);
        Self {
            motion: VectorKinematics {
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
        position: Position,
    ) {
        if !append || self.head >= self.len {
            self.holding = position.cell_floor();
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
        for v in [self.motion.velocity, self.motion.facing] {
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
}
