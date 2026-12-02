// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Slot-owned projectile flight in Q32.32 cells.
use super::events::{Bucket, Event};
use super::hash::Fnv;
use super::projectile_math as math;
use super::*;
use engine_schema::{LocomotorDef, LocomotorMode, Trajectory};

pub(super) fn valid_locomotor(locomotor: &LocomotorDef) -> bool {
    let Some(profile) = &locomotor.projectile else {
        return false;
    };
    let one = 1_i64 << 32;
    let common = locomotor.mode == Some(LocomotorMode::Ballistic)
        && locomotor
            .speed
            .is_none_or(|speed| (1..=one).contains(&speed))
        && (0..=(64_i64 << 32)).contains(&profile.scatter)
        && (1..=65535).contains(&profile.lifetime);
    common
        && match profile.trajectory {
            Trajectory::Linear => {
                profile.height == 0 && profile.flight_time == 0 && profile.turn_rate == 0
            }
            Trajectory::Arc => {
                (1..=(1024_i64 << 32)).contains(&profile.height)
                    && (1..=profile.lifetime).contains(&profile.flight_time)
                    && profile.turn_rate == 0
                    && locomotor.speed.is_none()
            }
            Trajectory::Guided => {
                profile.height == 0
                    && profile.flight_time == 0
                    && (1..=one).contains(&profile.turn_rate)
            }
            Trajectory::Vertical | Trajectory::Raise => {
                (1..=(1024_i64 << 32)).contains(&profile.height)
                    && profile.flight_time == 0
                    && profile.turn_rate == 0
            }
        }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Flight {
    source: SlotHandle,
    caster_house: HouseId,
    target: Option<SlotHandle>,
    origin: Position,
    aim: Position,
    scatter_x: i64,
    scatter_y: i64,
    origin_z: SimFixed,
    aim_z: SimFixed,
    heading: (i64, i64),
    age: u32,
    phase: u8,
    speed: i64,
    firepower: i64,
    spawned: bool,
}

pub(super) struct FlightUpdate {
    entity: SlotHandle,
    flight: Flight,
    next: SpatialPose,
    spawn: bool,
    arrived: bool,
    expired: bool,
}

impl Flight {
    pub(super) fn hash(&self, hash: &mut Fnv) {
        hash.u32(self.source.slot);
        hash.u32(self.source.generation);
        hash.u8(u8::from(self.target.is_some()));
        if let Some(target) = self.target {
            hash.u32(target.slot);
            hash.u32(target.generation);
        }
        hash.u32(self.caster_house.0);
        hash.i64(self.aim.x.to_bits());
        hash.i64(self.aim.y.to_bits());
        hash.i64(self.origin.x.to_bits());
        hash.i64(self.origin.y.to_bits());
        hash.i64(self.scatter_x);
        hash.i64(self.scatter_y);
        hash.i64(self.origin_z.to_bits());
        hash.i64(self.aim_z.to_bits());
        hash.i64(self.heading.0);
        hash.i64(self.heading.1);
        hash.u32(self.age);
        hash.u8(self.phase);
        hash.i64(self.speed);
        hash.i64(self.firepower);
        hash.u8(u8::from(self.spawned));
    }
}

impl Sim {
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
        let speed = locomotor.speed.unwrap_or(1_i64 << 32);
        let scatter = locomotor
            .projectile
            .as_ref()
            .ok_or(StepError::InvalidProjectileTemplate(template))?
            .scatter;
        if !(1..=(1_i64 << 32)).contains(&speed) {
            return Err(StepError::InvalidProjectileTemplate(template));
        }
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
                origin: position,
                aim,
                scatter_x,
                scatter_y,
                origin_z: source_pose.z,
                aim_z,
                heading: math::direction(position, aim),
                age: 0,
                phase: 0,
                speed,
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
            .is_some_and(|flight| flight.target.is_none())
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

    /// Advances flights present before auto weapons run. New shots start next frame.
    pub(super) fn advance_projectiles<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        let mut updates = std::mem::take(&mut self.projectile_updates);
        updates.clear();
        for (&slot, &stored_flight) in self
            .entities
            .projectiles
            .slots
            .iter()
            .zip(&self.entities.projectiles.values)
        {
            let mut flight = stored_flight;
            let entity = SlotHandle {
                slot,
                generation: self.entities.generations[slot as usize],
            };
            let spawn = !flight.spawned;
            flight.spawned = true;
            debug_assert!(self.is_alive_slot(entity));
            let current = self.stored_spatial_pose(slot as usize);
            let template = self.entities.templates[slot as usize];
            let def = &self.rules.templates()[template.0 as usize];
            let profile = self.rules.locomotors
                [def.locomotor.expect("projectile locomotor").0 as usize]
                .projectile
                .as_ref()
                .expect("projectile profile");
            flight.age += 1;
            if profile.trajectory == Trajectory::Guided
                && let Some(target) = flight
                    .target
                    .and_then(|target| self.spatial_pose_slot(target))
            {
                flight.aim = Position {
                    x: SimFixed::from_bits(math::offset(
                        target.position.x.to_bits(),
                        flight.scatter_x,
                    )),
                    y: SimFixed::from_bits(math::offset(
                        target.position.y.to_bits(),
                        flight.scatter_y,
                    )),
                };
                flight.aim_z = self.projectile_aim_z(target, flight.aim);
            }
            let (position, z, arrived) = match profile.trajectory {
                Trajectory::Linear | Trajectory::Guided => {
                    let (position, arrived) = if profile.trajectory == Trajectory::Linear {
                        math::linear(current.position, flight.aim, flight.speed)
                    } else {
                        let (position, heading, arrived) = math::guided(
                            current.position,
                            flight.aim,
                            flight.speed,
                            profile.turn_rate,
                            flight.heading,
                        );
                        flight.heading = heading;
                        (position, arrived)
                    };
                    let z = math::advance_z(
                        current.position,
                        position,
                        flight.aim,
                        current.z,
                        flight.aim_z,
                        arrived,
                    );
                    (position, z, arrived)
                }
                Trajectory::Arc => {
                    let (position, z) = math::arc(
                        flight.origin,
                        flight.aim,
                        flight.origin_z,
                        flight.aim_z,
                        profile.height,
                        flight.age,
                        profile.flight_time,
                    );
                    (position, z, flight.age >= profile.flight_time)
                }
                Trajectory::Vertical | Trajectory::Raise => {
                    let cruise = flight
                        .origin_z
                        .to_bits()
                        .max(flight.aim_z.to_bits())
                        .saturating_add(profile.height);
                    let current_z = current.z.to_bits();
                    if profile.trajectory == Trajectory::Raise && flight.phase == 0 {
                        let z = current_z.saturating_add(flight.speed).min(cruise);
                        if z == cruise {
                            flight.phase = 1;
                        }
                        (current.position, SimFixed::from_bits(z), false)
                    } else if flight.phase < 2 {
                        let z = current_z.saturating_add(flight.speed).min(cruise);
                        let (position, horizontal_arrived) =
                            math::linear(current.position, flight.aim, flight.speed);
                        if horizontal_arrived && z == cruise {
                            flight.phase = 2;
                        }
                        (position, SimFixed::from_bits(z), false)
                    } else {
                        let z = current_z
                            .saturating_sub(flight.speed)
                            .max(flight.aim_z.to_bits());
                        (
                            current.position,
                            SimFixed::from_bits(z),
                            z == flight.aim_z.to_bits(),
                        )
                    }
                }
            };
            let next = SpatialPose {
                position,
                z,
                ..current
            };
            updates.push(FlightUpdate {
                entity,
                flight,
                next,
                spawn,
                arrived,
                expired: !arrived && flight.age >= profile.lifetime,
            });
        }
        // Every trajectory above reads one world snapshot. Publish all movement
        // before any spawn or arrival event can change another projectile.
        for (stored, update) in self.entities.projectiles.values.iter_mut().zip(&updates) {
            *stored = update.flight;
        }
        for update in &updates {
            self.commit_spatial_pose(update.entity, update.next);
        }
        // Only roots and terminal flights need canonical ordering; ordinary
        // motion is independent and already committed from the snapshot.
        updates.retain(|update| update.spawn || update.arrived || update.expired);
        updates.sort_unstable_by_key(|update| update.entity.slot);
        for update in updates.drain(..) {
            let FlightUpdate {
                entity,
                flight,
                spawn,
                arrived,
                expired,
                ..
            } = update;
            if !self.is_alive_slot(entity) {
                continue;
            }
            if spawn && !*fused {
                self.drain::<TRACE>(
                    Event {
                        bucket: Some(Bucket::Spawn),
                        subject: SlotTarget::Entity(entity),
                        source: Some(flight.source),
                        caster_house: Some(flight.caster_house),
                        target: flight.target,
                        target_cell: flight.target.is_none().then(|| flight.aim.cell_floor()),
                        depth: 0,
                        sequence_parent: None,
                    },
                    &[],
                    frame_derived,
                    fused,
                );
            }
            if !self.is_alive_slot(entity) {
                continue;
            }
            if arrived && (!*fused || self.presentation.is_some()) {
                let target = flight.target.filter(|&target| {
                    self.position_slot(target)
                        .is_some_and(|position| position.cell_floor() == flight.aim.cell_floor())
                });
                if self.presentation.is_some() {
                    self.record_presentation(PresentationEvent::ProjectileArrived {
                        projectile: self.registry.id(entity).expect("live projectile"),
                        template: self.entities.templates[entity.slot as usize],
                        pose: self
                            .spatial_pose_slot(entity)
                            .expect("live projectile pose"),
                        target: target.and_then(|target| self.registry.id(target)),
                    });
                }
                if !*fused {
                    self.drain::<TRACE>(
                        Event {
                            bucket: Some(Bucket::ReachTarget),
                            subject: SlotTarget::Entity(entity),
                            source: Some(flight.source),
                            caster_house: Some(flight.caster_house),
                            target,
                            target_cell: flight.target.is_none().then(|| flight.aim.cell_floor()),
                            depth: 0,
                            sequence_parent: None,
                        },
                        &[],
                        frame_derived,
                        fused,
                    );
                }
            }
            if (arrived || expired) && self.is_alive_slot(entity) {
                self.despawn_entity::<TRACE>(entity);
            }
        }
        self.projectile_updates = updates;
    }
}

#[cfg(test)]
mod pose_tests;

#[cfg(test)]
mod tests;
