// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Temporary vector movement of live ground entities. Identity and components stay mounted.
use super::*;
use engine_schema::LocomotorId;
mod landing;
#[cfg(test)]
mod landing_tests;
mod override_transition;
mod step;

use vector_body::{GroundContactPolicy, MotionPhase, VectorBody, VectorGuidance};
use vector_motion::{Vector3, VectorKinematics, VectorParams, VectorState};

impl Sim {
    pub(crate) fn status_locomotor(&self, entity: SlotHandle) -> Result<Option<LocomotorId>, ()> {
        self.entities.statuses.locomotor(entity)
    }

    /// Resolves an active ground override without interpreting a vector profile
    /// as permission to leave the grid. A tie between different profiles pauses
    /// ground motion until the conflict is removed.
    pub(crate) fn effective_ground_locomotor(
        &self,
        entity: SlotHandle,
    ) -> Result<Option<LocomotorId>, ()> {
        self.ground_locomotor_for_override(entity, self.status_locomotor(entity))
    }

    pub(crate) fn ground_locomotor_for_override(
        &self,
        entity: SlotHandle,
        selected: Result<Option<LocomotorId>, ()>,
    ) -> Result<Option<LocomotorId>, ()> {
        let base = self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize]
            .locomotor;
        let selected = self.effective_locomotor_for_override(entity, selected)?;
        Ok(selected
            .filter(|id| {
                self.rules
                    .locomotors
                    .get(id.0 as usize)
                    .is_some_and(|def| movement::is_ground_mode(def.mode))
            })
            .or(base))
    }

    pub(crate) fn impulse_profile(
        &self,
        entity: SlotHandle,
        explicit: Option<LocomotorId>,
    ) -> Result<LocomotorId, DiagnosticKind> {
        if !self.is_alive_slot(entity)
            || !self.can_relocate_topology(entity)
            || self.entities.vector_events.get(entity.slot).is_some()
        {
            return Err(DiagnosticKind::InvalidImpulse);
        }
        let template =
            &self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize];
        if template.locomotor.is_none()
            || match self.entities.vector_bodies.get(entity.slot) {
                Some(body) => {
                    body.phase != MotionPhase::Body
                        || !matches!(body.guidance, VectorGuidance::Inertial)
                }
                None => !self.movement.has_anchor(entity),
            }
        {
            return Err(DiagnosticKind::InvalidImpulse);
        }
        let profile = match explicit {
            Some(id) => id,
            None => self
                .status_locomotor(entity)
                .map_err(|()| DiagnosticKind::ConflictingLocomotorOverrides)?
                .or(template.locomotor)
                .ok_or(DiagnosticKind::InvalidImpulse)?,
        };
        if !self
            .rules
            .locomotors
            .get(profile.0 as usize)
            .is_some_and(|profile| {
                matches!(
                    profile.mode,
                    Some(
                        engine_schema::LocomotorMode::Ballistic
                            | engine_schema::LocomotorMode::Flight
                    )
                ) && vector_motion::valid_locomotor(profile)
            })
        {
            return Err(DiagnosticKind::InvalidImpulse);
        }
        Ok(profile)
    }

    pub(crate) fn resolve_impulse(
        &self,
        target: SlotHandle,
        origin: SlotHandle,
        vector: (i64, i64, i64),
        radial: i64,
    ) -> Option<(i128, i128, i128)> {
        let a = self.spatial_pose_slot(origin)?;
        let b = self.spatial_pose_slot(target)?;
        let point = |p: SpatialPose| Vector3 {
            x: p.position.x.to_bits(),
            y: p.position.y.to_bits(),
            z: p.z.to_bits(),
        };
        let direction = vector_motion::direction(point(a), point(b));
        let axis =
            |v: i64, n: i64| i128::from(v) + i128::from(n) * i128::from(radial) / (1_i128 << 32);
        Some((
            axis(vector.0, direction.x),
            axis(vector.1, direction.y),
            axis(vector.2, direction.z),
        ))
    }

    pub(crate) fn apply_impulse(
        &mut self,
        entity: SlotHandle,
        impulse: (i128, i128, i128),
        profile: LocomotorId,
        explicit: bool,
    ) {
        let clamp = |v: i128| v.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
        if impulse == (0, 0, 0) {
            return;
        }
        if let Some(state) = self.entities.vector_bodies.get_mut(entity.slot) {
            state.motion.velocity = Vector3 {
                x: clamp(i128::from(state.motion.velocity.x).saturating_add(impulse.0)),
                y: clamp(i128::from(state.motion.velocity.y).saturating_add(impulse.1)),
                z: clamp(i128::from(state.motion.velocity.z).saturating_add(impulse.2)),
            };
            let preserve_flight = !explicit
                && !state.explicit
                && self
                    .rules
                    .locomotors
                    .get(state.profile.0 as usize)
                    .is_some_and(|def| def.mode == Some(engine_schema::LocomotorMode::Flight));
            if !preserve_flight {
                state.profile = profile;
            }
            state.explicit = explicit;
            state.blocked = false;
            state.landing_cell = None;
            state.timed_out = false;
            state.halted = false;
            state.age = 0;
            return;
        }
        let Some(pose) = self.spatial_pose_slot(entity) else {
            return;
        };
        let delta = Vector3 {
            x: clamp(impulse.0),
            y: clamp(impulse.1),
            z: clamp(impulse.2),
        };
        let facing = self.movement.facing(entity);
        let motion = VectorKinematics {
            velocity: delta,
            facing: vector_motion::direction(Vector3::default(), delta),
            homing_active: false,
        };
        let mut body = VectorBody::new(
            profile,
            pose,
            motion,
            MotionPhase::Body,
            VectorGuidance::Inertial,
            GroundContactPolicy::LandToGrid,
        );
        body.explicit = explicit;
        body.ground_facing = facing;
        self.take_off_with_body(entity, body);
    }

    pub(crate) fn queue_airborne_event(
        &mut self,
        entity: SlotHandle,
        kind: usize,
        cell: Option<CellCoord>,
    ) {
        self.queue_airborne_hit(entity, kind, cell, None);
    }

    pub(crate) fn queue_airborne_hit(
        &mut self,
        entity: SlotHandle,
        kind: usize,
        cell: Option<CellCoord>,
        target: Option<SlotHandle>,
    ) {
        let bucket = match kind {
            0 => Bucket::Landed,
            1 => Bucket::LandingBlocked,
            2 => Bucket::MotionTimeout,
            _ => Bucket::ReachTarget,
        };
        self.publish_air_event(entity, bucket, cell, target, None, None);
    }

    fn queue_landing(
        &mut self,
        entity: SlotHandle,
        node: engine_map::SurfaceNode,
        source: Option<SlotHandle>,
        landed: bool,
    ) {
        let (bucket, target) = if landed {
            (Bucket::Landed, None)
        } else {
            // Named surfaces and current occupants only. A reservation in
            // front of a moving actor is not an entity standing underneath.
            let occupant = self
                .actual_ground_occupants_node(node)
                .into_iter()
                .flatten()
                .find(|&other| other != entity);
            (Bucket::LandingBlocked, occupant)
        };
        let surface = crate::SurfaceTarget {
            node,
            position: Position::at_cell_center(node.cell),
        };
        self.publish_air_event(
            entity,
            bucket,
            Some(node.cell),
            target,
            Some(surface),
            source.filter(|&actor| self.is_alive_slot(actor)),
        );
    }

    fn publish_air_event(
        &mut self,
        entity: SlotHandle,
        bucket: Bucket,
        target_cell: Option<CellCoord>,
        target: Option<SlotHandle>,
        target_surface: Option<crate::SurfaceTarget>,
        source: Option<SlotHandle>,
    ) {
        self.queue_vector_event(
            MotionPhase::Body,
            self.frame,
            Event {
                bucket: Some(bucket),
                subject: SlotTarget::Entity(entity),
                source,
                caster_house: self.owner_slot(source.unwrap_or(entity)),
                target,
                target_cell,
                target_surface,
                depth: 0,
                sequence_parent: None,
            },
        );
    }

    pub(crate) fn air_event_pending(&self, entity: SlotHandle, kind: usize) -> bool {
        let bucket = match kind {
            0 => Bucket::Landed,
            1 => Bucket::LandingBlocked,
            2 => Bucket::MotionTimeout,
            _ => Bucket::ReachTarget,
        };
        self.vector_event_pending(entity, bucket)
    }
}

#[cfg(test)]
mod tests;
