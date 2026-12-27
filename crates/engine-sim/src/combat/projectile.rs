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

#[derive(Clone, Copy)]
pub(crate) struct EmissionOrigin {
    pub pose: SpatialPose,
    pub source: Option<SlotHandle>,
    pub firepower: i64,
}

pub(crate) fn valid_locomotor(locomotor: &LocomotorDef) -> bool {
    locomotor.mode == Some(LocomotorMode::Ballistic) && vector_motion::valid_locomotor(locomotor)
}

fn vector(position: Position, z: SimFixed) -> Vector3 {
    Vector3 {
        x: position.x.to_bits(),
        y: position.y.to_bits(),
        z: z.to_bits(),
    }
}

fn projectile_origin(
    source: SpatialPose,
    target: Position,
    offset: (i64, i64, i64),
    pivot: i64,
    facing: u16,
    axis: Option<u16>,
) -> Vector3 {
    let mut origin = vector(source.position, source.z);
    let (forward, left, up) = offset;
    if forward != 0 || left != 0 {
        let basis = if let Some(yaw) = axis {
            vector_motion::facing_vector(yaw)
        } else if source.position == target {
            vector_motion::facing_vector(facing)
        } else {
            vector_motion::direction(origin, vector(target, source.z))
        };
        let adjust = |position: i64, parallel: i64, perpendicular: i64| {
            let delta = (i128::from(forward) * i128::from(parallel)
                + i128::from(left) * i128::from(perpendicular))
                / (1_i128 << 32);
            position.saturating_add(delta as i64)
        };
        origin.x = adjust(origin.x, basis.x, basis.y);
        origin.y = adjust(origin.y, basis.y, -basis.x);
    }

    if pivot != 0 {
        let chassis = vector_motion::facing_vector(facing);
        let shift = |v: i64| ((i128::from(v) * i128::from(pivot)) / (1_i128 << 32)) as i64;
        origin.x = origin.x.saturating_add(shift(chassis.x));
        origin.y = origin.y.saturating_add(shift(chassis.y));
    }
    origin.z = origin.z.saturating_add(up);
    origin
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
    pub(crate) fn launch_queue(
        &self,
        template: TemplateId,
    ) -> Option<engine_schema::QueueManagerId> {
        self.rules.launch_queue(template)
    }

    /// Public hull state only. Never project hidden entities or the queue contents.
    pub fn launch_exhausted(&self, id: EntityId, round: TemplateId) -> Option<bool> {
        let source = self.registry.get(id)?;
        Some(self.local_queue_free(source, self.launch_queue(round)?) == 0)
    }

    /// The common birth path already dispatched this projectile's OnSpawn.
    pub(crate) fn mark_projectile_spawn_notified(&mut self, entity: SlotHandle) {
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
    pub(crate) fn launch_projectile(
        &mut self,
        source: SlotHandle,
        target: SlotHandle,
        template: TemplateId,
        firepower: i64,
    ) -> Result<SlotHandle, StepError> {
        let owner = self
            .owner_slot(source)
            .ok_or(StepError::InvalidProjectileSource)?;
        self.launch_projectile_for_house(source, target, template, firepower, owner, 0)
    }

    pub(crate) fn launch_projectile_for_house(
        &mut self,
        source: SlotHandle,
        target: SlotHandle,
        template: TemplateId,
        firepower: i64,
        owner: HouseId,
        burst_index: u16,
    ) -> Result<SlotHandle, StepError> {
        self.weapon_muzzle_pose(source)
            .ok_or(StepError::InvalidProjectileSource)?;
        let target_pose = self
            .spatial_pose_slot(target)
            .ok_or(StepError::InvalidProjectileTarget)?;
        self.launch_projectile_to(
            (Some(source), None),
            (Some(target), target_pose),
            template,
            firepower,
            owner,
            burst_index,
        )
    }

    pub(crate) fn launch_projectile_at_cell(
        &mut self,
        source: SlotHandle,
        cell: CellCoord,
        template: TemplateId,
        firepower: i64,
        owner: HouseId,
        burst_index: u16,
    ) -> Result<SlotHandle, StepError> {
        let target_pose = self
            .ground_pose_at_cell(cell)
            .ok_or(StepError::InvalidProjectileTarget)?;
        self.launch_projectile_to(
            (Some(source), None),
            (None, target_pose),
            template,
            firepower,
            owner,
            burst_index,
        )
    }

    pub(crate) fn launch_projectile_at_surface(
        &mut self,
        source: SlotHandle,
        target: SurfaceTarget,
        template: TemplateId,
        firepower: i64,
        owner: HouseId,
        burst_index: u16,
    ) -> Result<SlotHandle, StepError> {
        let target_pose = self
            .surface_target_pose(target)
            .ok_or(StepError::InvalidProjectileTarget)?;
        self.launch_projectile_to(
            (Some(source), None),
            (None, target_pose),
            template,
            firepower,
            owner,
            burst_index,
        )
    }

    /// A detached launch can retain attribution without borrowing a mount or ammo.
    pub(crate) fn emit_projectile(
        &mut self,
        target: SpatialPose,
        template: TemplateId,
        house: HouseId,
        origin: Option<EmissionOrigin>,
    ) -> Result<SlotHandle, StepError> {
        self.launch_projectile_to(
            (
                origin.and_then(|o| o.source),
                Some(origin.map_or(target, |o| o.pose)),
            ),
            (None, target),
            template,
            origin.map_or(1_i64 << 32, |o| o.firepower),
            house,
            0,
        )
    }

    fn launch_projectile_to(
        &mut self,
        (source, detached): (Option<SlotHandle>, Option<SpatialPose>),
        (target, target_pose): (Option<SlotHandle>, SpatialPose),
        template: TemplateId,
        firepower: i64,
        owner: HouseId,
        burst_index: u16,
    ) -> Result<SlotHandle, StepError> {
        let mount = source.filter(|_| detached.is_none());
        let source_pose = detached
            .or_else(|| mount.and_then(|id| self.weapon_muzzle_pose(id)))
            .ok_or(StepError::InvalidProjectileSource)?;
        let mut target_position = target_pose.position;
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
        let mut params = VectorParams::from_locomotor(locomotor);
        let profile = locomotor
            .vector_motion
            .as_ref()
            .ok_or(StepError::InvalidProjectileTemplate(template))?;
        let hold = profile.launch.hold;
        // The source and house remain authoritative for credits, even for
        // payloads with their own damage rather than a launcher multiplier.
        let firepower = if profile.launch.independent_firepower {
            1_i64 << 32
        } else {
            firepower
        };
        if let Some(queue) = self.launch_queue(template)
            && mount.is_none_or(|id| self.local_queue_free(id, queue) == 0)
        {
            return Err(StepError::InvalidProjectileSource);
        }
        let scatter = profile.scatter;
        let mut launch = profile.launch_velocity;
        let spread = profile.launch.velocity_spread;
        let homing = profile.tracking.enabled();
        let profile_id = def.locomotor.expect("validated ballistic locomotor");
        let time_scale = profile.arc_time_scale;
        let offset = profile.muzzle_offset(burst_index);
        let facing = mount.and_then(|id| self.weapon_facing(id)).unwrap_or(0);
        // Attached launch offsets rotate with the mount, even with an off-axis target.
        let axis = mount
            .and_then(|id| self.entities.aim_axes.get(id.slot))
            .and_then(|a| a.facing)
            .or_else(|| hold.map(|_| facing));
        let muzzle = |point| {
            projectile_origin(
                source_pose,
                point,
                offset,
                profile.launch_pivot,
                facing,
                axis,
            )
        };
        let mut origin = muzzle(target_position);
        if profile.lead_factor > 0
            && let Some(target) = target
            && let Some((heading, speed)) = self.ground_travel_estimate(target)
        {
            let ticks = vector_motion::ballistic_flight_time(
                origin,
                vector(target_position, target_pose.z),
                params.gravity,
                profile.lifetime,
                time_scale,
            );
            let advance =
                ((i128::from(speed) * i128::from(profile.lead_factor)) >> 32) * i128::from(ticks);
            let dir = vector_motion::facing_vector(heading);
            let axis = |value: SimFixed, component: i64| {
                let bits = i128::from(value.to_bits()) + ((advance * i128::from(component)) >> 32);
                SimFixed::from_bits(bits.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
            };
            let predicted = Position {
                x: axis(target_position.x, dir.x),
                y: axis(target_position.y, dir.y),
            };
            if self.terrain_z(predicted).is_some() {
                target_position = predicted;
                origin = muzzle(predicted);
            }
        }
        let launch_pose = SpatialPose {
            position: Position {
                x: SimFixed::from_bits(origin.x),
                y: SimFixed::from_bits(origin.y),
            },
            z: SimFixed::from_bits(origin.z),
            layer: Layer::Air,
            surface_id: 0,
        };
        let lifetime = profile.lifetime;
        let entity = self.register_spawn(template, owner, launch_pose)?;
        let seed =
            engine_math::mix_u64(
                self.frame
                    ^ source.map_or(0, |id| {
                        (u64::from(id.slot) << 32) ^ u64::from(id.generation)
                    }),
            ) ^ engine_math::mix_u64((u64::from(entity.slot) << 32) ^ u64::from(entity.generation));
        if let Some((x, y, z)) = spread {
            let mut impulse = engine_math::mix_u64(!seed);
            for (axis, radius) in [(&mut launch.0, x), (&mut launch.1, y), (&mut launch.2, z)] {
                impulse = engine_math::mix_u64(impulse);
                *axis = axis.saturating_add(math::scatter(impulse, radius));
            }
        }
        let scatter_x = math::scatter(seed, scatter);
        let scatter_y = math::scatter(seed ^ 0xd1b54a32d192ed03, scatter);
        let aim = Position {
            x: SimFixed::from_bits(math::offset(target_position.x.to_bits(), scatter_x)),
            y: SimFixed::from_bits(math::offset(target_position.y.to_bits(), scatter_y)),
        };
        let (aim_z, aim_surface) = self.projectile_aim(target_pose, aim);
        let guidance = PointGuidance {
            aim,
            aim_z,
            target,
            aim_surface,
            scatter_x,
            scatter_y,
            blend_span: 0,
        };
        let guidance = if homing {
            VectorGuidance::TrackEntity(guidance)
        } else {
            VectorGuidance::Point(guidance)
        };
        let goal = vector(aim, aim_z);
        if params.initial_aim == engine_schema::InitialAim::Ballistic && params.flight_time == 0 {
            params.flight_time = vector_motion::ballistic_flight_time(
                origin,
                goal,
                params.gravity,
                lifetime,
                time_scale,
            );
        }
        let mut motion = vector_motion::launch(
            origin,
            goal,
            params,
            Vector3 {
                x: launch.0,
                y: launch.1,
                z: launch.2,
            },
        )
        .kinematics();
        if let Some(a) = params.ascent {
            let heading = axis.map(vector_motion::facing_vector).unwrap_or_else(|| {
                vector_motion::direction(
                    origin,
                    Vector3 {
                        z: origin.z,
                        ..goal
                    },
                )
            });
            motion.facing = vector_motion::incline(heading, a.rest);
        }
        let mut body = VectorBody::new(
            profile_id,
            launch_pose,
            motion,
            MotionPhase::Projectile,
            guidance,
            GroundContactPolicy::Impact,
        );
        body.bounces_left = self.rules.locomotors[profile_id.0 as usize]
            .vector_motion
            .as_ref()
            .map_or(0, |profile| profile.bounce_count);
        body.launcher = Some(LauncherContext {
            source,
            caster_house: owner,
            origin_z: source_pose.z,
            burst_index: if hold.is_some() { burst_index } else { 0 },
            firepower,
        });
        self.entities.vector_bodies.insert(entity.slot, body);
        if let (Some((link, _)), Some(source)) = (hold, source) {
            self.materialize_data_link(source, entity, link);
        }
        if hold.is_none() && detached.is_none() {
            self.observe_launch(entity, body);
        }
        Ok(entity)
    }

    /// Report actual release, never the start of a cancellable hold.
    fn observe_launch(&mut self, entity: SlotHandle, body: VectorBody) {
        if self.presentation.is_none() {
            return;
        }
        let Some(context) = body.launcher else {
            return;
        };
        let Some(point) = body.point_guidance() else {
            return;
        };
        let Some(source) = context.source else { return };
        let Some(source_pose) = self.weapon_muzzle_pose(source) else {
            return;
        };
        self.record_presentation(PresentationEvent::ProjectileLaunched {
            projectile: self.registry.id(entity).expect("registered projectile"),
            template: self.entities.templates[entity.slot as usize],
            source: self.registry.id(source).expect("validated source"),
            source_pose,
            source_facing: self.weapon_facing(source).expect("validated source"),
            target: point.target.and_then(|target| self.registry.id(target)),
            pose: self
                .spatial_pose_slot(entity)
                .expect("registered projectile pose"),
            aim: point.aim,
            aim_z: point.aim_z,
        });
    }

    /// Current logical age and release deadline of a live staged projectile.
    /// A deferred vector update must not advance either presentation clock.
    pub fn staged_launch_clock(&self, id: EntityId) -> Option<(u32, u16)> {
        let entity = self.registry.get(id)?;
        let body = self.entities.vector_bodies.get(entity.slot)?;
        body.launcher?;
        let profile = self.rules.locomotors[body.profile.0 as usize]
            .vector_motion
            .as_ref()?;
        let (_, release) = profile.launch.hold?;
        (!body.terminal && !body.timed_out).then_some((body.age, release))
    }

    /// Orientation of a stationary, attached projectile. Free flight uses displacement.
    pub fn held_direction(&self, id: EntityId) -> Option<[i64; 3]> {
        let entity = self.registry.get(id)?;
        let body = self.entities.vector_bodies.get(entity.slot)?;
        body.launcher?;
        let profile = self.rules.locomotors[body.profile.0 as usize]
            .vector_motion
            .as_ref()?;
        profile.launch.ascent?;
        let (_, delay) = profile.launch.hold?;
        let f = body.motion.facing;
        (!body.terminal && body.age <= u32::from(delay)).then_some([f.x, f.y, f.z])
    }

    pub(crate) fn impact_firepower(&self, entity: SlotHandle) -> Option<i64> {
        self.is_alive_slot(entity)
            .then(|| self.entities.vector_bodies.get(entity.slot))
            .flatten()
            .and_then(|flight| flight.launcher.map(|context| context.firepower))
    }

    pub(crate) fn impact_origin_z(&self, entity: SlotHandle) -> Option<SimFixed> {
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

    fn projectile_aim(&self, target: SpatialPose, aim: Position) -> (SimFixed, Option<u16>) {
        if target.layer != Layer::Ground {
            return (target.z, None);
        }
        if target.position.cell_floor() == aim.cell_floor() {
            return (target.z, Some(target.surface_id));
        }
        let point = SurfaceTarget {
            node: engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(target.surface_id),
                cell: aim.cell_floor(),
            },
            position: aim,
        };
        if let Some(pose) = self.surface_target_pose(point) {
            return (pose.z, Some(target.surface_id));
        }
        self.terrain_z(aim)
            .map_or((target.z, None), |z| (z, Some(0)))
    }
}

#[cfg(test)]
mod pose_tests;

#[cfg(test)]
mod impact_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod b3_tests;
#[cfg(test)]
mod b4_tests;
