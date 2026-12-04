// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Slot-owned projectile flight in Q32.32 cells.
mod step;
use super::projectile_math as math;
use super::vector_body::{
    GroundContactPolicy, LauncherContext, MotionPhase, PointGuidance, VectorBody, VectorGuidance,
};
use super::vector_motion::{self, Vector3, VectorParams};
use super::*;
use engine_schema::{LocomotorDef, LocomotorMode};

pub(super) fn valid_locomotor(locomotor: &LocomotorDef) -> bool {
    locomotor.mode == Some(LocomotorMode::Ballistic) && vector_motion::valid_locomotor(locomotor)
}

fn vector(position: Position, z: SimFixed) -> Vector3 {
    Vector3 {
        x: position.x.to_bits(),
        y: position.y.to_bits(),
        z: z.to_bits(),
    }
}

impl VectorBody {
    fn point_guidance(&self) -> Option<&PointGuidance> {
        match &self.guidance {
            VectorGuidance::Point(point) | VectorGuidance::TrackEntity(point) => Some(point),
            _ => None,
        }
    }

    fn point_guidance_mut(&mut self) -> Option<&mut PointGuidance> {
        match &mut self.guidance {
            VectorGuidance::Point(point) | VectorGuidance::TrackEntity(point) => Some(point),
            _ => None,
        }
    }
}

impl Sim {
    /// The common birth path already dispatched this projectile's OnSpawn.
    pub(super) fn mark_projectile_spawn_notified(&mut self, entity: SlotHandle) {
        self.entities
            .vector_bodies
            .get_mut(entity.slot)
            .expect("new ballistic projectile has flight state")
            .spawned = true;
    }

    /// Launch from two live handles. The projectile does not occupy a ground cell.
    /// Non-guided projectiles aim at the target's launch position. Impact binds
    /// Target only if the same generation is still in the destination cell.
    /// The submitting bucket validates statuses after all writes are visible.
    #[cfg(test)]
    pub(super) fn launch_projectile(
        &mut self,
        source: SlotHandle,
        target: SlotHandle,
        template: TemplateId,
        firepower: i64,
    ) -> Result<SlotHandle, StepError> {
        let owner = self
            .owner_slot(source)
            .ok_or(StepError::InvalidProjectileSource)?;
        self.launch_projectile_for_house(source, target, template, firepower, owner)
    }

    pub(super) fn launch_projectile_for_house(
        &mut self,
        source: SlotHandle,
        target: SlotHandle,
        template: TemplateId,
        firepower: i64,
        owner: HouseId,
    ) -> Result<SlotHandle, StepError> {
        self.spatial_pose_slot(source)
            .ok_or(StepError::InvalidProjectileSource)?;
        let target_pose = self
            .spatial_pose_slot(target)
            .ok_or(StepError::InvalidProjectileTarget)?;
        self.launch_projectile_to(
            source,
            Some(target),
            target_pose,
            template,
            firepower,
            owner,
        )
    }

    pub(super) fn launch_projectile_at_cell(
        &mut self,
        source: SlotHandle,
        cell: CellCoord,
        template: TemplateId,
        firepower: i64,
        owner: HouseId,
    ) -> Result<SlotHandle, StepError> {
        let target_pose = self
            .ground_pose_at_cell(cell)
            .ok_or(StepError::InvalidProjectileTarget)?;
        self.launch_projectile_to(source, None, target_pose, template, firepower, owner)
    }

    fn launch_projectile_to(
        &mut self,
        source: SlotHandle,
        target: Option<SlotHandle>,
        target_pose: SpatialPose,
        template: TemplateId,
        firepower: i64,
        owner: HouseId,
    ) -> Result<SlotHandle, StepError> {
        let source_pose = self
            .spatial_pose_slot(source)
            .ok_or(StepError::InvalidProjectileSource)?;
        let position = source_pose.position;
        let target_position = target_pose.position;
        let def = self
            .rules
            .templates()
            .get(template.0 as usize)
            .ok_or(StepError::InvalidProjectileTemplate(template))?;
        let locomotor = def
            .locomotor
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
            .filter(|l| valid_locomotor(l))
            .ok_or(StepError::InvalidProjectileTemplate(template))?;
        let params = VectorParams::from_locomotor(locomotor);
        let profile = locomotor
            .vector_motion
            .as_ref()
            .ok_or(StepError::InvalidProjectileTemplate(template))?;
        let scatter = profile.scatter;
        let launch = profile.launch_velocity;
        let homing = profile.homing;
        let profile_id = def.locomotor.expect("validated ballistic locomotor");
        let entity = self.register_spawn(
            template,
            owner,
            SpatialPose {
                position,
                z: source_pose.z,
                layer: Layer::Air,
                surface_id: 0,
            },
        )?;
        let seed =
            engine_math::mix_u64(
                self.frame ^ (u64::from(source.slot) << 32) ^ u64::from(source.generation),
            ) ^ engine_math::mix_u64((u64::from(entity.slot) << 32) ^ u64::from(entity.generation));
        let scatter_x = math::scatter(seed, scatter);
        let scatter_y = math::scatter(seed ^ 0xd1b54a32d192ed03, scatter);
        let aim = Position {
            x: SimFixed::from_bits(math::offset(target_position.x.to_bits(), scatter_x)),
            y: SimFixed::from_bits(math::offset(target_position.y.to_bits(), scatter_y)),
        };
        let aim_z = self.projectile_aim_z(target_pose, aim);
        let guidance = PointGuidance {
            aim,
            aim_z,
            target,
            target_was_air: target_pose.layer == Layer::Air,
            scatter_x,
            scatter_y,
        };
        let guidance = if homing {
            VectorGuidance::TrackEntity(guidance)
        } else {
            VectorGuidance::Point(guidance)
        };
        let motion = vector_motion::launch(
            vector(position, source_pose.z),
            vector(aim, aim_z),
            params,
            Vector3 {
                x: launch.0,
                y: launch.1,
                z: launch.2,
            },
        )
        .kinematics();
        let mut body = VectorBody::new(
            profile_id,
            source_pose,
            motion,
            MotionPhase::Projectile,
            guidance,
            GroundContactPolicy::Impact,
        );
        body.launcher = Some(LauncherContext {
            source,
            caster_house: owner,
            origin_z: source_pose.z,
            firepower,
        });
        self.entities.vector_bodies.insert(entity.slot, body);
        if self.presentation.is_some() {
            self.record_presentation(PresentationEvent::ProjectileLaunched {
                projectile: self.registry.id(entity).expect("registered projectile"),
                template,
                source: self.registry.id(source).expect("validated source"),
                source_pose,
                source_facing: self.facing_slot(source).expect("validated source"),
                target: target.and_then(|target| self.registry.id(target)),
                pose: self
                    .spatial_pose_slot(entity)
                    .expect("registered projectile pose"),
                aim,
                aim_z,
            });
        }
        Ok(entity)
    }

    pub(super) fn is_ground_projectile(&self, entity: SlotHandle) -> bool {
        self.is_alive_slot(entity)
            && self
                .entities
                .vector_bodies
                .get(entity.slot)
                .is_some_and(|flight| {
                    flight.launcher.is_some()
                        && (flight
                            .point_guidance()
                            .is_some_and(|point| point.target.is_none())
                            || (flight.impact_cell.is_some() && flight.impact_target.is_none()))
                })
    }

    pub(super) fn is_swept_projectile_impact(&self, entity: SlotHandle) -> bool {
        self.is_alive_slot(entity)
            && self
                .entities
                .vector_bodies
                .get(entity.slot)
                .is_some_and(|flight| flight.launcher.is_some() && flight.impact_cell.is_some())
    }

    pub(super) fn impact_firepower(&self, entity: SlotHandle) -> Option<i64> {
        self.is_alive_slot(entity)
            .then(|| self.entities.vector_bodies.get(entity.slot))
            .flatten()
            .and_then(|flight| flight.launcher.map(|context| context.firepower))
    }

    pub(super) fn impact_origin_z(&self, entity: SlotHandle) -> Option<SimFixed> {
        self.entities
            .vector_bodies
            .get(entity.slot)
            .filter(|_| self.is_alive_slot(entity))
            .and_then(|flight| flight.launcher.map(|context| context.origin_z))
    }

    /// Altitude above the ground plane for a projectile in flight, in Q32.32 cells.
    pub fn projectile_altitude(&self, id: EntityId) -> Option<SimFixed> {
        let entity = self.registry.get(id)?;
        self.entities.vector_bodies.get(entity.slot)?.launcher?;
        let pose = self.spatial_pose_slot(entity)?;
        let ground = self
            .terrain_z(pose.position)
            .unwrap_or(SimFixed::from_bits(0));
        Some(SimFixed::from_bits(
            pose.z.to_bits().saturating_sub(ground.to_bits()),
        ))
    }

    fn projectile_aim_z(&self, target: SpatialPose, aim: Position) -> SimFixed {
        if target.position.cell_floor() == aim.cell_floor() {
            target.z
        } else {
            self.terrain_z(aim).unwrap_or(target.z)
        }
    }
}

#[cfg(test)]
mod pose_tests;

#[cfg(test)]
mod impact_tests;

#[cfg(test)]
mod tests;
