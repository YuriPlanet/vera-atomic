// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Persistent, map-bounded point flight for controllable entities.
use super::*;
mod course;
mod reassignment;
pub(crate) use reassignment::ServiceBinding;
mod service;
mod service_host;
pub(crate) use super::service::{ServiceLease, ServicePhase};
pub(crate) use service_host::ServiceHostState;
mod step;
#[cfg(test)]
mod tests;

use crate::vector_body::Leg;
use course::{course_target, service_guide};
use vector_body::{MotionPhase, VectorBody, VectorGuidance, WaypointGuidance};
use vector_motion::{Vector3, VectorKinematics, VectorParams, VectorState};
const ONE: i64 = 1_i64 << 32;

pub(crate) fn valid_controlled_profile(locomotor: &engine_schema::LocomotorDef) -> bool {
    locomotor.valid_controlled_flight()
}

impl VectorBody {
    pub(crate) fn waypoints(&self) -> Option<&WaypointGuidance> {
        match &self.guidance {
            VectorGuidance::Waypoints(waypoints) => Some(waypoints),
            _ => None,
        }
    }

    pub(crate) fn waypoints_mut(&mut self) -> Option<&mut WaypointGuidance> {
        match &mut self.guidance {
            VectorGuidance::Waypoints(waypoints) => Some(waypoints),
            _ => None,
        }
    }
}
impl WaypointGuidance {
    fn begin(&self) -> u8 {
        if self.head < self.len
            && let Leg::Patrol(first) = self.legs[usize::from(self.head)]
        {
            first
        } else {
            self.head
        }
    }
    pub(crate) fn engaging(&self) -> bool {
        self.head < self.len && self.legs[usize::from(self.head)] == Leg::Engage
    }
    pub(crate) fn remaining(&self) -> usize {
        usize::from(self.len - self.begin())
    }
    pub(crate) fn clear_orders(&mut self) {
        self.head = 0;
        self.len = 0;
        self.contact = None;
        self.approach_retry = false;
        self.route = false;
    }
    pub(crate) fn set_order(
        &mut self,
        points: &[CellCoord],
        append: bool,
        patrol: bool,
        route: bool,
        position: Position,
    ) {
        if !append || self.head >= self.len {
            self.holding = position.cell_floor();
            self.clear_orders();
        } else {
            let begin = self.begin();
            for index in begin..self.len {
                let to = usize::from(index - begin);
                self.points[to] = self.points[usize::from(index)];
                self.legs[to] = self.legs[usize::from(index)].shifted(begin);
            }
            self.head -= begin;
            self.len -= begin;
        }
        let leg = if patrol {
            Leg::Patrol(self.len)
        } else {
            Leg::Move
        };
        for &point in points {
            self.points[usize::from(self.len)] = point;
            self.legs[usize::from(self.len)] = leg;
            self.len += 1;
        }
        self.route = route;
    }
    pub(crate) fn arrived(&mut self) {
        self.approach_retry = false;
        self.contact = None;
        self.arrivals = self.arrivals.saturating_add(1);
        let index = self.head as usize;
        let next = self.head + 1;
        if let Leg::Patrol(patrol) = self.legs[index]
            && (next == self.len || self.legs[usize::from(next)] != self.legs[index])
        {
            self.cycles = self.cycles.saturating_add(1);
            if next == self.len {
                self.head = patrol;
            } else {
                // Complete this patrol before executing appended legs. Preserve
                // the action of every following point while rotating the loop.
                let old_points = self.points;
                let following = self.len - next;
                for index in next..self.len {
                    let dest = usize::from(index - next);
                    self.points[dest] = old_points[usize::from(index)];
                    self.legs[dest] = self.legs[usize::from(index)].shifted(next);
                }
                for index in 0..next - patrol {
                    let dest = usize::from(following + index);
                    self.points[dest] = old_points[usize::from(patrol + index)];
                    self.legs[dest] = Leg::Patrol(following);
                }
                self.head = 0;
                self.len = following + next - patrol;
            }
        } else {
            self.head = next;
            if self.head == self.len {
                // A resource route still owns this controller between legs.
                self.head = 0;
                self.len = 0;
            }
        }
    }
}

impl Sim {
    pub(crate) fn template_air_profile(
        &self,
        template: TemplateId,
    ) -> Option<engine_schema::LocomotorId> {
        let id = self.rules.templates().get(template.0 as usize)?.locomotor?;
        let profile = self.rules.locomotors.get(id.0 as usize)?;
        (profile.mode == Some(engine_schema::LocomotorMode::Flight)).then_some(id)
    }
    // Only controllers that actually spawn airborne may skip the spawn lease.
    pub(crate) fn airborne_spawn_profile(
        &self,
        template: TemplateId,
    ) -> Option<engine_schema::LocomotorId> {
        self.template_air_profile(template).filter(|id| {
            self.rules.locomotors[id.0 as usize]
                .vector_motion
                .as_ref()
                .is_some_and(|motion| !motion.lands_when_idle())
        })
    }

    pub(crate) fn air_spawn_pose(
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
    pub(crate) fn mount_air_flight(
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
        if def.min_speed_per_tick > 0 && velocity.x == 0 && velocity.y == 0 {
            velocity.x = def.min_speed_per_tick;
        }
        let facing = vector_motion::direction(Vector3::default(), velocity);
        let motion = VectorKinematics {
            velocity,
            facing,
            homing_active: false,
        };
        let mut body = VectorBody::new(
            profile,
            pose,
            motion,
            MotionPhase::Body,
            VectorGuidance::Waypoints(WaypointGuidance::new(pose)),
            def.ground_contact.into(),
        );
        body.ground_facing = vector_motion::vector_facing(facing, 0);
        self.entities.vector_bodies.insert(entity.slot, body);
    }
}
