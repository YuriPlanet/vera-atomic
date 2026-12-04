// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Slot-owned projectile flight in Q32.32 cells.
mod step;
use super::hash::Fnv;
use super::projectile_math as math;
use super::vector_motion::{self, Vector3, VectorKinematics, VectorParams};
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

#[derive(Clone, Copy, Debug)]
pub(super) struct Flight {
    source: SlotHandle,
    caster_house: HouseId,
    target: Option<SlotHandle>,
    target_was_air: bool,
    aim: Position,
    scatter_x: i64,
    scatter_y: i64,
    origin_z: SimFixed,
    aim_z: SimFixed,
    motion: VectorKinematics,
    age: u32,
    terminal: bool,
    arrival_pending: bool,
    timeout_pending: bool,
    impact_target: Option<SlotHandle>,
    /// Actual crossed cell when a sweep ended the flight early.
    impact_cell: Option<CellCoord>,
    arrival_at: u64,
    timeout_at: u64,
    firepower: i64,
    spawned: bool,
}

#[derive(Clone, Copy)]
enum FlightEvent {
    None,
    Spawn,
    Reach,
    Timeout,
}

#[derive(Clone, Copy)]
pub(super) struct FlightUpdate {
    entity: SlotHandle,
    flight: Flight,
    next: SpatialPose,
    spawn: bool,
    arrived: bool,
    collision: Option<Option<SlotHandle>>,
    event: FlightEvent,
    event_frame: u64,
}

impl Flight {
    pub(super) fn facing(&self) -> u16 {
        vector_motion::vector_facing(self.motion.facing, 0)
    }
    pub(super) fn hash(&self, hash: &mut Fnv) {
        hash.u32(self.source.slot);
        hash.u32(self.source.generation);
        hash.u8(u8::from(self.target.is_some()));
        if let Some(target) = self.target {
            hash.u32(target.slot);
            hash.u32(target.generation);
        }
        hash.u8(u8::from(self.target_was_air));
        hash.u32(self.caster_house.0);
        hash.i64(self.aim.x.to_bits());
        hash.i64(self.aim.y.to_bits());
        hash.i64(self.scatter_x);
        hash.i64(self.scatter_y);
        hash.i64(self.origin_z.to_bits());
        hash.i64(self.aim_z.to_bits());
        for vector in [self.motion.velocity, self.motion.facing] {
            hash.i64(vector.x);
            hash.i64(vector.y);
            hash.i64(vector.z);
        }
        hash.u8(u8::from(self.motion.homing_active));
        hash.u32(self.age);
        hash.u8(u8::from(self.terminal));
        hash.u8(u8::from(self.arrival_pending));
        hash.u8(u8::from(self.timeout_pending));
        hash.u64(self.arrival_at);
        hash.u64(self.timeout_at);
        hash.u8(u8::from(self.impact_target.is_some()));
        if let Some(target) = self.impact_target {
            hash.u32(target.slot);
            hash.u32(target.generation);
        }
        hash.u8(u8::from(self.impact_cell.is_some()));
        if let Some(cell) = self.impact_cell {
            hash.u32(cell.x as u32);
            hash.u32(cell.y as u32);
        }
        hash.i64(self.firepower);
        hash.u8(u8::from(self.spawned));
    }
}

impl Sim {
    /// The common birth path already dispatched this projectile's OnSpawn.
    pub(super) fn mark_projectile_spawn_notified(&mut self, entity: SlotHandle) {
        self.entities
            .projectiles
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
        self.entities.projectiles.insert(
            entity.slot,
            Flight {
                source,
                caster_house: owner,
                target,
                target_was_air: target_pose.layer == Layer::Air,
                aim,
                scatter_x,
                scatter_y,
                origin_z: source_pose.z,
                aim_z,
                motion: vector_motion::launch(
                    vector(position, source_pose.z),
                    vector(aim, aim_z),
                    params,
                    Vector3 {
                        x: launch.0,
                        y: launch.1,
                        z: launch.2,
                    },
                )
                .kinematics(),
                age: 0,
                terminal: false,
                arrival_pending: false,
                timeout_pending: false,
                impact_target: None,
                impact_cell: None,
                arrival_at: 0,
                timeout_at: 0,
                firepower,
                spawned: false,
            },
        );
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
        self.entities
            .projectiles
            .get(entity.slot)
            .is_some_and(|flight| {
                flight.target.is_none()
                    || (flight.impact_cell.is_some() && flight.impact_target.is_none())
            })
    }

    pub(super) fn is_swept_projectile_impact(&self, entity: SlotHandle) -> bool {
        self.entities
            .projectiles
            .get(entity.slot)
            .is_some_and(|flight| flight.impact_cell.is_some())
    }

    pub(super) fn impact_firepower(&self, entity: SlotHandle) -> Option<i64> {
        self.is_alive_slot(entity)
            .then(|| self.entities.projectiles.get(entity.slot))
            .flatten()
            .map(|flight| flight.firepower)
    }

    pub(super) fn impact_origin_z(&self, entity: SlotHandle) -> Option<SimFixed> {
        self.entities
            .projectiles
            .get(entity.slot)
            .filter(|_| self.is_alive_slot(entity))
            .map(|flight| flight.origin_z)
    }

    /// Altitude above the ground plane for a projectile in flight, in Q32.32 cells.
    pub fn projectile_altitude(&self, id: EntityId) -> Option<SimFixed> {
        let entity = self.registry.get(id)?;
        self.entities.projectiles.get(entity.slot)?;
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
