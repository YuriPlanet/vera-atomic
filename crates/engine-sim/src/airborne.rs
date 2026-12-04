// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Temporary vector movement of live ground entities. Identity and components stay mounted.
use super::*;
use engine_schema::LocomotorId;
mod step;

use vector_motion::{Vector3, VectorKinematics, VectorParams, VectorState};

const LANDING_RADIUS: i32 = 4;

type Update = (
    SlotHandle,
    AirborneState,
    SpatialPose,
    Option<SimFixed>,
    bool,
    bool,
    Option<(Option<SlotHandle>, CellCoord)>,
);

#[derive(Default)]
pub(super) struct Scratch {
    slots: Vec<u32>,
    updates: Vec<Update>,
    pending: Vec<(u64, u32, u8)>,
}

/// One outstanding occurrence of each terminal notification per live entity.
/// A new launch is rejected until these roots have started dispatch.
#[derive(Clone, Copy, Default)]
pub(super) struct PendingEvents {
    frames: [Option<u64>; 4],
    cells: [Option<CellCoord>; 4],
    houses: [Option<HouseId>; 4],
    targets: [Option<SlotHandle>; 4],
}

impl PendingEvents {
    pub(super) fn hash(&self, h: &mut hash::Fnv) {
        for (((frame, cell), house), target) in self
            .frames
            .into_iter()
            .zip(self.cells)
            .zip(self.houses)
            .zip(self.targets)
        {
            if let Some(frame) = frame {
                h.u8(1);
                h.u64(frame);
                if let Some(cell) = cell {
                    h.u8(1);
                    h.u32(cell.x as u32);
                    h.u32(cell.y as u32);
                } else {
                    h.u8(0);
                }
                if let Some(target) = target {
                    h.u8(1);
                    h.u32(target.slot);
                    h.u32(target.generation);
                } else {
                    h.u8(0);
                }
                if let Some(house) = house {
                    h.u8(1);
                    h.u32(house.0);
                } else {
                    h.u8(0);
                }
            } else {
                h.u8(0);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct AirborneState {
    motion: VectorKinematics,
    profile: LocomotorId,
    explicit: bool,
    age: u32,
    blocked: bool,
    landing_cell: Option<CellCoord>,
    timed_out: bool,
    halted: bool,
    pub(super) ground_facing: u16,
}

impl AirborneState {
    #[cfg(test)]
    pub(super) fn motion(&self) -> VectorKinematics {
        self.motion
    }

    pub(super) fn hash(&self, h: &mut hash::Fnv) {
        for v in [self.motion.velocity, self.motion.facing] {
            h.i64(v.x);
            h.i64(v.y);
            h.i64(v.z);
        }
        h.u8(self.motion.homing_active as u8);
        h.u32(self.profile.0);
        h.u8(self.explicit as u8);
        h.u32(self.age);
        h.u8(self.blocked as u8);
        if let Some(cell) = self.landing_cell {
            h.u8(1);
            h.u32(cell.x as u32);
            h.u32(cell.y as u32);
        } else {
            h.u8(0);
        }
        h.u8(self.timed_out as u8);
        h.u8(self.halted as u8);
        h.u32(u32::from(self.ground_facing));
    }
}

impl Sim {
    pub(super) fn status_locomotor(&self, entity: SlotHandle) -> Result<Option<LocomotorId>, ()> {
        self.entities.statuses.locomotor(entity)
    }

    /// Resolves an active ground override without interpreting a vector profile
    /// as permission to leave the grid. A tie between different profiles pauses
    /// ground motion until the conflict is removed.
    pub(super) fn effective_ground_locomotor(
        &self,
        entity: SlotHandle,
    ) -> Result<Option<LocomotorId>, ()> {
        self.ground_locomotor_for_override(entity, self.status_locomotor(entity))
    }

    pub(super) fn ground_locomotor_for_override(
        &self,
        entity: SlotHandle,
        selected: Result<Option<LocomotorId>, ()>,
    ) -> Result<Option<LocomotorId>, ()> {
        let base = self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize]
            .locomotor;
        let selected = selected?;
        Ok(selected
            .filter(|id| {
                self.rules
                    .locomotors
                    .get(id.0 as usize)
                    .is_some_and(|def| movement::is_ground_mode(def.mode))
            })
            .or(base))
    }

    pub(super) fn impulse_profile(
        &self,
        entity: SlotHandle,
        explicit: Option<LocomotorId>,
    ) -> Result<LocomotorId, DiagnosticKind> {
        if !self.is_alive_slot(entity)
            || !self.can_relocate_topology(entity)
            || self.entities.airborne_events.get(entity.slot).is_some()
        {
            return Err(DiagnosticKind::InvalidImpulse);
        }
        let template =
            &self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize];
        if template.locomotor.is_none()
            || (self.entities.airborne.get(entity.slot).is_none()
                && !self.movement.has_anchor(entity))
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

    pub(super) fn resolve_impulse(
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

    pub(super) fn apply_impulse(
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
        if let Some(state) = self.entities.airborne.get_mut(entity.slot) {
            state.motion.velocity = Vector3 {
                x: clamp(i128::from(state.motion.velocity.x).saturating_add(impulse.0)),
                y: clamp(i128::from(state.motion.velocity.y).saturating_add(impulse.1)),
                z: clamp(i128::from(state.motion.velocity.z).saturating_add(impulse.2)),
            };
            state.profile = profile;
            state.explicit = explicit;
            state.blocked = false;
            state.landing_cell = None;
            state.timed_out = false;
            state.halted = false;
            state.age = 0;
            return;
        }
        let Some(mut pose) = self.spatial_pose_slot(entity) else {
            return;
        };
        let delta = Vector3 {
            x: clamp(impulse.0),
            y: clamp(impulse.1),
            z: clamp(impulse.2),
        };
        let facing = self.movement.facing(entity);
        self.cancel_gather(&[entity]);
        self.movement.despawn(entity);
        let motion = VectorKinematics {
            velocity: delta,
            facing: vector_motion::direction(Vector3::default(), delta),
            homing_active: false,
        };
        self.entities.airborne.insert(
            entity.slot,
            AirborneState {
                motion,
                profile,
                explicit,
                age: 0,
                blocked: false,
                landing_cell: None,
                timed_out: false,
                halted: false,
                ground_facing: facing,
            },
        );
        pose.layer = Layer::Air;
        pose.surface_id = 0;
        self.commit_spatial_pose(entity, pose);
    }

    fn landing_cell(&self, entity: SlotHandle, center: CellCoord) -> Option<CellCoord> {
        let map = self.map.as_deref()?;
        let locomotor = self.effective_ground_locomotor(entity).ok()??;
        let locomotor = self.rules.locomotors.get(locomotor.0 as usize);
        let mask = locomotor.map_or(1, |l| l.surfaces.0);
        for radius in 0_i32..=LANDING_RADIUS {
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    if dx.abs().max(dy.abs()) != radius {
                        continue;
                    }
                    let Some(x) = center.x.checked_add(dx) else {
                        continue;
                    };
                    let Some(y) = center.y.checked_add(dy) else {
                        continue;
                    };
                    let cell = CellCoord { x, y };
                    if map.cell(cell).is_some_and(|c| {
                        c.allows_surface(mask)
                            && locomotor.is_none_or(|l| {
                                l.speed_by_land
                                    .get(c.land_type as usize)
                                    .is_some_and(|speed| *speed > 0)
                            })
                    }) && self.movement.cell_available(Some(map), cell)
                    {
                        return Some(cell);
                    }
                }
            }
        }
        None
    }

    pub(super) fn queue_airborne_event(
        &mut self,
        entity: SlotHandle,
        kind: usize,
        cell: Option<CellCoord>,
    ) {
        self.queue_airborne_hit(entity, kind, cell, None);
    }

    pub(super) fn queue_airborne_hit(
        &mut self,
        entity: SlotHandle,
        kind: usize,
        cell: Option<CellCoord>,
        target: Option<SlotHandle>,
    ) {
        let house = self.owner_slot(entity);
        if self.entities.airborne_events.get(entity.slot).is_none() {
            self.entities
                .airborne_events
                .insert(entity.slot, PendingEvents::default());
        }
        let events = self
            .entities
            .airborne_events
            .get_mut(entity.slot)
            .expect("pending events");
        debug_assert!(events.frames[kind].is_none());
        events.frames[kind] = Some(self.frame);
        events.cells[kind] = cell;
        events.houses[kind] = house;
        events.targets[kind] = target;
    }

    fn drain_airborne_events<const TRACE: bool>(
        &mut self,
        scratch: &mut Scratch,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        if *fused {
            return;
        }
        scratch.pending.clear();
        for &slot in &self.entities.airborne_events.slots {
            let events = self
                .entities
                .airborne_events
                .get(slot)
                .expect("pending slot");
            for (kind, frame) in events.frames.iter().enumerate() {
                if let Some(frame) = frame {
                    scratch.pending.push((*frame, slot, kind as u8));
                }
            }
        }
        scratch.pending.sort_unstable();
        for &(_, slot, kind) in &scratch.pending {
            if *fused {
                break;
            }
            let Some(events) = self.entities.airborne_events.get_mut(slot) else {
                continue;
            };
            if events.frames[kind as usize].take().is_none() {
                continue;
            }
            let cell = events.cells[kind as usize].take();
            let house = events.houses[kind as usize].take();
            let target = events.targets[kind as usize].take();
            if events.frames.iter().all(Option::is_none) {
                self.entities.airborne_events.remove(slot);
            }
            let entity = SlotHandle {
                slot,
                generation: self.entities.generations[slot as usize],
            };
            if !self.is_alive_slot(entity) {
                continue;
            }
            let bucket = match kind {
                0 => Bucket::Landed,
                1 => Bucket::LandingBlocked,
                2 => Bucket::MotionTimeout,
                _ => Bucket::ReachTarget,
            };
            self.drain::<TRACE>(
                Event {
                    bucket: Some(bucket),
                    subject: SlotTarget::Entity(entity),
                    source: None,
                    caster_house: house,
                    target,
                    target_cell: cell,
                    depth: 0,
                    sequence_parent: None,
                },
                &[],
                frame_derived,
                fused,
            );
        }
        scratch.pending.clear();
    }

    pub(super) fn air_event_pending(&self, entity: SlotHandle, kind: usize) -> bool {
        self.entities
            .airborne_events
            .get(entity.slot)
            .is_some_and(|events| events.frames[kind].is_some())
    }

    pub(super) fn drain_pending_airborne<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        let mut scratch = std::mem::take(&mut self.airborne_scratch);
        self.drain_airborne_events::<TRACE>(&mut scratch, frame_derived, fused);
        self.airborne_scratch = scratch;
    }
}

#[cfg(test)]
mod tests;
