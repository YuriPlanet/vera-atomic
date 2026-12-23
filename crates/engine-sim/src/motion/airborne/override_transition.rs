// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic transitions between grid leases and free-space movement.
use super::*;
use crate::vector_body::{VectorControl, WaypointGuidance};

#[derive(Clone, Copy)]
pub(crate) enum VectorController {
    Vector(LocomotorId),
    GroundDescent {
        vector: LocomotorId,
        ground: Option<LocomotorId>,
    },
}

impl VectorController {
    pub(crate) fn vector(self) -> LocomotorId {
        match self {
            Self::Vector(id) | Self::GroundDescent { vector: id, .. } => id,
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum OverrideTransition {
    None,
    UpdateBody,
    Takeoff,
    WaitExplicit,
}

impl Sim {
    /// Resolve a vector profile while retaining an impulse's launch fallback.
    pub(crate) fn vector_controller(
        &self,
        entity: SlotHandle,
        body: &VectorBody,
    ) -> Result<VectorController, ()> {
        if body.explicit {
            return Ok(VectorController::Vector(body.profile));
        }
        if self
            .entities
            .statuses
            .locomotor_reconciliation_pending(entity)
        {
            return Err(());
        }
        let effective =
            self.effective_locomotor_for_override(entity, self.status_locomotor(entity))?;
        let descent_vector = self
            .rules
            .locomotors
            .get(body.profile.0 as usize)
            .filter(|def| def.mode == Some(engine_schema::LocomotorMode::Flight))
            .map(|_| body.profile)
            .or_else(|| self.template_air_profile(self.entities.templates[entity.slot as usize]));
        let ground = effective.filter(|id| {
            self.rules
                .locomotors
                .get(id.0 as usize)
                .is_some_and(|def| movement::is_ground_mode(def.mode))
        });
        if (ground.is_some() || effective.is_none())
            && let Some(vector) = descent_vector
        {
            return Ok(VectorController::GroundDescent { vector, ground });
        }
        Ok(VectorController::Vector(
            effective
                .filter(|id| {
                    self.rules
                        .locomotors
                        .get(id.0 as usize)
                        .is_some_and(vector_motion::valid_locomotor)
                })
                .unwrap_or(body.profile),
        ))
    }
    /// Resolve a status override against the template's native controller.
    pub(crate) fn effective_locomotor_for_override(
        &self,
        entity: SlotHandle,
        selected: Result<Option<LocomotorId>, ()>,
    ) -> Result<Option<LocomotorId>, ()> {
        let template =
            &self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize];
        let base = template.locomotor;
        if let Ok(Some(id)) = selected
            && !template.permits_controller(self.rules.locomotors.get(id.0 as usize).ok_or(())?)
        {
            return Err(());
        }

        selected.map(|selected| selected.or(base))
    }

    /// Apply one settled status edge. `previous_resolved` preserves the last
    /// unambiguous selection across a conflict, so suspension cannot rearm an
    /// unchanged controller or repeat a takeoff. The raw edge still wakes a
    /// ground search after the conflict is cleared.
    pub(crate) fn reconcile_locomotor_override(
        &mut self,
        entity: SlotHandle,
        before: Result<Option<LocomotorId>, ()>,
        after: Result<Option<LocomotorId>, ()>,
        previous_resolved: Option<LocomotorId>,
    ) -> bool {
        let previous = self
            .effective_locomotor_for_override(entity, Ok(previous_resolved))
            .ok()
            .flatten();
        let next = self.effective_locomotor_for_override(entity, after);
        let profile = next
            .ok()
            .flatten()
            .filter(|next| Some(*next) != previous)
            .and_then(|id| {
                self.rules
                    .locomotors
                    .get(id.0 as usize)
                    .map(|def| (id, def))
            });
        let controlled =
            profile.is_some_and(|(_, def)| crate::air_flight::valid_controlled_profile(def));
        let ballistic = profile.is_some_and(|(_, def)| {
            def.mode == Some(engine_schema::LocomotorMode::Ballistic)
                && vector_motion::valid_locomotor(def)
        });
        let passive_descent = matches!(next, Ok(None))
            && previous.is_some()
            && self
                .entities
                .vector_bodies
                .get(entity.slot)
                .is_some_and(|body| {
                    !body.explicit
                        && self
                            .rules
                            .locomotors
                            .get(body.profile.0 as usize)
                            .is_some_and(|def| {
                                def.mode == Some(engine_schema::LocomotorMode::Flight)
                            })
                });
        let supported = controlled
            || ballistic
            || passive_descent
            || profile.is_some_and(|(_, def)| movement::is_ground_mode(def.mode));
        let contact = profile.and_then(|(_, def)| {
            def.vector_motion
                .as_ref()
                .map(|def| def.ground_contact.into())
        });
        let next_id = profile.map(|(id, _)| id);
        let transition = if !supported {
            OverrideTransition::None
        } else if let Some(body) = self.entities.vector_bodies.get(entity.slot) {
            if body.phase == MotionPhase::Body
                && matches!(
                    body.guidance,
                    VectorGuidance::Inertial | VectorGuidance::Waypoints(_)
                )
            {
                if body.explicit && controlled {
                    OverrideTransition::WaitExplicit
                } else if !body.explicit {
                    OverrideTransition::UpdateBody
                } else {
                    OverrideTransition::None
                }
            } else {
                OverrideTransition::None
            }
        } else if controlled
            && self.movement.has_anchor(entity)
            && self.can_take_off_with_load(entity)
        {
            OverrideTransition::Takeoff
        } else {
            OverrideTransition::None
        };
        if transition == OverrideTransition::WaitExplicit
            || (transition != OverrideTransition::None
                && self.entities.vector_events.get(entity.slot).is_some())
        {
            return false;
        }
        if next.is_err()
            && self
                .effective_locomotor_for_override(entity, before)
                .is_ok()
        {
            if after.ok().flatten().is_some_and(|id| {
                self.rules
                    .locomotors
                    .get(id.0 as usize)
                    .is_some_and(|l| l.mode == Some(engine_schema::LocomotorMode::Flight))
            }) {
                self.record_air_profile_problem(entity);
            } else {
                self.record_locomotor_conflict(entity);
            }
        }
        if self.ground_locomotor_for_override(entity, before)
            != self.ground_locomotor_for_override(entity, after)
        {
            self.ground_locomotor_changed(entity);
        }
        if transition == OverrideTransition::None {
            return true;
        }
        let replace_flight_profile = controlled
            && (self
                .template_air_profile(self.entities.templates[entity.slot as usize])
                .is_some()
                || self
                    .entities
                    .vector_bodies
                    .get(entity.slot)
                    .and_then(|body| self.rules.locomotors.get(body.profile.0 as usize))
                    .is_some_and(|profile| {
                        profile.mode == Some(engine_schema::LocomotorMode::Flight)
                    }));
        let pose = self.stored_spatial_pose(entity.slot as usize);
        if transition == OverrideTransition::UpdateBody {
            let body = self
                .entities
                .vector_bodies
                .get_mut(entity.slot)
                .expect("preflighted body");
            body.age = 0;
            body.timed_out = false;
            body.halted = false;
            body.blocked = false;
            body.landing_cell = None;
            body.motion.homing_active = false;
            if controlled {
                if replace_flight_profile {
                    body.profile = next_id.expect("controlled profile");
                }
                if !matches!(body.guidance, VectorGuidance::Waypoints(_)) {
                    body.guidance = VectorGuidance::Waypoints(WaypointGuidance::new(pose));
                    body.ground_contact = contact.expect("validated vector profile");
                } else {
                    body.ground_contact = contact.expect("validated vector profile");
                }
            } else if ballistic {
                body.guidance = VectorGuidance::Inertial;
                body.ground_contact = contact.expect("validated vector profile");
            } else {
                body.guidance = VectorGuidance::Inertial;
                body.ground_contact = GroundContactPolicy::LandToGrid;
            }
        } else {
            self.take_off_controlled(entity, next_id.expect("controlled profile"));
        }
        true
    }

    /// Transfer a preflighted ground actor and its existing pose to free space.
    /// Both authored impulses and controlled takeoff use the same lease and
    /// contact cleanup, including nonzero surface anchors.
    pub(crate) fn take_off_with_body(&mut self, entity: SlotHandle, body: VectorBody) {
        let Some(mut pose) = self.spatial_pose_slot(entity) else {
            return;
        };
        self.cancel_gather(&[entity]);
        self.movement.despawn(entity);
        self.entities.vector_bodies.insert(entity.slot, body);
        pose.layer = Layer::Air;
        pose.surface_id = 0;
        self.commit_spatial_pose(entity, pose);
    }

    /// Start controlled flight without changing the ground position or facing.
    pub(crate) fn take_off_controlled(&mut self, entity: SlotHandle, profile: LocomotorId) {
        let Some(pose) = self.spatial_pose_slot(entity) else {
            return;
        };
        let Some(def) = self
            .rules
            .locomotors
            .get(profile.0 as usize)
            .filter(|def| crate::air_flight::valid_controlled_profile(def))
            .and_then(|def| def.vector_motion.as_ref())
        else {
            return;
        };
        let facing = self.movement.facing(entity);
        let direction = vector_motion::facing_vector(facing);
        let horizontal = |component: i64| {
            ((i128::from(component) * i128::from(def.min_speed_per_tick)) >> 32) as i64
        };
        let body_motion = VectorKinematics {
            velocity: Vector3 {
                x: horizontal(direction.x),
                y: horizontal(direction.y),
                z: 0,
            },
            facing: direction,
            homing_active: false,
        };
        let mut body = VectorBody::new(
            profile,
            pose,
            body_motion,
            MotionPhase::Body,
            VectorGuidance::Waypoints(WaypointGuidance::new(pose)),
            def.ground_contact.into(),
        );
        body.ground_facing = facing;
        self.take_off_with_body(entity, body);
    }

    /// Ground profiles have no vector parameters. Reuse the last flight
    /// controller's lift rate, falling back to the authored ground speed when
    /// it has no lift. The original vector profile remains the sweep profile.
    pub(crate) fn prepare_ground_descent(
        &mut self,
        entity: SlotHandle,
        body: &mut VectorBody,
        old: SpatialPose,
        ground_profile: Option<LocomotorId>,
        work: (&mut usize, &mut bool),
    ) -> Option<VectorControl> {
        let VectorController::GroundDescent { vector, .. } =
            self.vector_controller(entity, body).ok()?
        else {
            return None;
        };
        let flight = self.rules.locomotors.get(vector.0 as usize)?;
        if flight.mode != Some(engine_schema::LocomotorMode::Flight) {
            return None;
        }
        let mut params = VectorParams::from_locomotor(flight);
        let ground_speed = ground_profile
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
            .and_then(|ground| ground.speed_per_tick)
            .unwrap_or(params.speed_per_tick);
        let rate = if params.lift_rate > 0 {
            params.lift_rate
        } else {
            ground_speed
        };
        if rate <= 0 {
            self.record_air_profile_problem(entity);
            return None;
        }
        params.lift_rate = rate;
        params.preferred_height = self.terrain_z(old.position)?.to_bits();
        params.homing = false;
        params.homing_altitude_enabled = false;
        params.thrust = 0;
        params.min_speed_per_tick = 0;
        params.gravity = 0;
        if params.max_fall_speed <= 0 {
            params.max_fall_speed = rate;
        }
        if body.blocked && body.ground_contact == GroundContactPolicy::LandToGrid {
            let radius = flight
                .vector_motion
                .as_ref()
                .map_or(0, |m| m.landing_radius);
            match self.blocked_landing_available(entity, old, body.landing_cell, radius, work.0) {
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
        body.ground_contact = GroundContactPolicy::LandToGrid;
        if let Some(target) = self.desired_facing(entity) {
            let limit = i32::from(flight.turn_step());
            let delta = i32::from(target.wrapping_sub(body.ground_facing) as i16);
            let next = if limit == 0 {
                target
            } else {
                body.ground_facing
                    .wrapping_add(delta.clamp(-limit, limit) as u16)
            };
            if next != body.ground_facing {
                body.ground_facing = next;
                body.motion.facing = vector_motion::facing_vector(next);
            }
        }
        body.age = body.age.saturating_add(1);
        Some(VectorControl {
            vector: VectorState::from_pose(old, body.motion),
            params: (!body.blocked && !body.timed_out).then_some(params),
            target: None,
            profile: vector,
            ignore: None,
            sweep: true,
            spawn: false,
        })
    }
}
