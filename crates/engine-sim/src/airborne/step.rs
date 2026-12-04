// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    #[cfg(test)]
    pub(crate) fn advance_airborne<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        let mut budget = VECTOR_COLLISION_BUDGET;
        self.advance_airborne_with_collision::<TRACE>(
            frame_derived,
            fused,
            &mut budget,
            &mut false,
        );
    }

    pub(crate) fn advance_airborne_with_collision<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
        collision_budget: &mut usize,
        collision_exhausted: &mut bool,
    ) {
        if self.entities.airborne.slots.is_empty() && self.entities.airborne_events.slots.is_empty()
        {
            return;
        }
        let mut scratch = std::mem::take(&mut self.airborne_scratch);
        self.drain_airborne_events::<TRACE>(&mut scratch, frame_derived, fused);
        scratch.slots.clear();
        scratch
            .slots
            .extend_from_slice(&self.entities.airborne.slots);
        scratch.slots.sort_unstable();
        let count = scratch.slots.len();
        for offset in 0..count {
            let slot = scratch.slots[(self.frame as usize % count + offset) % count];
            let entity = SlotHandle {
                slot,
                generation: self.entities.generations[slot as usize],
            };
            let mut state = *self.entities.airborne.get(slot).expect("airborne slot");
            if state.halted {
                continue;
            }
            let old_pose = self.stored_spatial_pose(slot as usize);
            if !state.explicit && self.status_locomotor(entity).is_err() {
                scratch
                    .updates
                    .push((entity, state, old_pose, None, false, false, None));
                continue;
            }
            let mut profile_id = state.profile;
            if !state.explicit
                && let Ok(Some(id)) = self.status_locomotor(entity)
                && self
                    .rules
                    .locomotors
                    .get(id.0 as usize)
                    .is_some_and(vector_motion::valid_locomotor)
            {
                profile_id = id;
            }
            let profile = &self.rules.locomotors[profile_id.0 as usize];
            let mut params = VectorParams::from_locomotor(profile);
            let current = old_pose.position;
            let base = self.terrain_z(current).map_or(0, SimFixed::to_bits);
            params.preferred_height = params.preferred_height.saturating_add(base);
            params.homing_altitude = params.homing_altitude.saturating_add(base);
            if !state.timed_out {
                state.age = state.age.saturating_add(1);
            }
            let initial = VectorState::from_pose(old_pose, state.motion);
            let mut body = vector_body::Body::advance(
                old_pose,
                initial,
                (!state.blocked && !state.timed_out).then_some(params),
                None,
                state.age,
            );
            let vector = profile
                .vector_motion
                .as_ref()
                .expect("validated vector profile");
            let proposed = body.pose();
            let collision = match body.sweep(
                self,
                proposed,
                vector,
                &[entity],
                collision_budget,
                collision_exhausted,
            ) {
                vector_collision::SweepResult::Clear => None,
                vector_collision::SweepResult::Hit { pose, target, cell } => {
                    if vector_collision::landed_on_terrain(self, old_pose, pose, cell, target) {
                        state.landing_cell = Some(cell);
                        None
                    } else {
                        body.set_velocity(Vector3::default());
                        state.halted = true;
                        Some((target, cell))
                    }
                }
                vector_collision::SweepResult::Exhausted => {
                    continue;
                }
            };
            let position = body.pose().position;
            let ground = state
                .landing_cell
                .and_then(|cell| self.map.as_ref()?.cell(cell))
                .map(|terrain| engine_math::terrain_level_z(terrain.height))
                .or_else(|| self.terrain_z(position));
            let contact = collision.is_none()
                && (state.landing_cell.is_some()
                    || state.blocked
                    || ground.is_none_or(|z| body.state().position.z <= z.to_bits()));
            if contact && state.landing_cell.is_none() {
                state.landing_cell = Some(position.cell_floor());
            }
            let timeout = collision.is_none()
                && !state.timed_out
                && profile
                    .vector_motion
                    .as_ref()
                    .is_some_and(|v| v.lifetime > 0 && state.age >= v.lifetime);
            if timeout {
                state.timed_out = true;
            }
            let (next, motion) = body.proposal();
            state.motion = motion;
            scratch
                .updates
                .push((entity, state, next, ground, contact, timeout, collision));
        }
        scratch.updates.sort_unstable_by_key(|update| update.0.slot);
        for (entity, mut state, mut pose, ground, contact, timeout, collision) in
            scratch.updates.drain(..)
        {
            if !self.is_alive_slot(entity) {
                continue;
            }
            let mut landed = false;
            if contact
                && let Some(cell) = self.landing_cell(
                    entity,
                    state.landing_cell.expect("contact has a landing cell"),
                )
            {
                let pose = self.ground_pose_at_cell(cell).expect("valid landing cell");
                self.movement.spawn(entity, pose.position);
                self.movement.set_facing(entity, state.ground_facing);
                self.commit_spatial_pose(entity, pose);
                self.entities.airborne.remove(entity.slot);
                self.queue_airborne_event(entity, 0, Some(cell));
                landed = true;
            } else {
                if contact {
                    if let Some(z) = ground {
                        pose.z = z;
                    }
                    state.motion.velocity = Vector3::default();
                    if !state.blocked {
                        self.queue_airborne_event(entity, 1, state.landing_cell);
                    }
                    state.blocked = true;
                }
                pose.layer = Layer::Air;
                pose.surface_id = 0;
                self.commit_spatial_pose(entity, pose);
                self.entities.airborne.insert(entity.slot, state);
            }
            if timeout && !landed {
                self.queue_airborne_event(entity, 2, None);
            }
            if let Some((target, cell)) = collision {
                self.queue_airborne_hit(entity, 3, Some(cell), target);
            }
        }
        self.drain_airborne_events::<TRACE>(&mut scratch, frame_derived, fused);
        self.airborne_scratch = scratch;
    }
}
