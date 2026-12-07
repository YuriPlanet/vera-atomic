// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// One deterministic vector-body pipeline, with event barriers between phases.
    pub(crate) fn advance_vector_bodies<const TRACE: bool>(
        &mut self,
        phase: MotionPhase,
        frame_derived: &mut usize,
        fused: &mut bool,
        budget: &mut usize,
        exhausted: &mut bool,
    ) {
        if phase == MotionPhase::Body {
            self.drain_vector_events::<TRACE>(phase, frame_derived, fused);
        }
        let mut scratch = std::mem::take(&mut self.vector_scratch);
        scratch.slots.clear();
        scratch.boundaries.clear();
        scratch.updates.clear();
        for (&slot, body) in self
            .entities
            .vector_bodies
            .slots
            .iter()
            .zip(&self.entities.vector_bodies.values)
        {
            if body.phase == phase {
                scratch.slot_bits.set(slot as usize, true);
            }
        }
        scratch
            .slots
            .extend(scratch.slot_bits.iter_from(0).map(|slot| slot as u32));
        for &slot in &scratch.slots {
            scratch.slot_bits.set(slot as usize, false);
        }
        let pivot = if scratch.slots.is_empty() {
            None
        } else {
            let start = self.frame as usize % scratch.slots.len();
            scratch.slots.rotate_left(start);
            Some(scratch.slots[0])
        };
        for &slot in &scratch.slots {
            let entity = SlotHandle {
                slot,
                generation: self.entities.generations[slot as usize],
            };
            let Some(&stored) = self.entities.vector_bodies.get(slot) else {
                continue;
            };
            let old = self.stored_spatial_pose(slot as usize);
            let mut body = stored;
            let control = match body.guidance {
                VectorGuidance::Point(_) | VectorGuidance::TrackEntity(_) => {
                    Some(self.prepare_point_guidance(entity, &mut body, old))
                }
                VectorGuidance::Inertial | VectorGuidance::Waypoints(_) => {
                    self.prepare_ground_vector(entity, &mut body, old)
                }
            };
            let Some(control) = control else { continue };
            let mut integrated = Body::advance(
                old,
                control.vector,
                control.params,
                control.target,
                body.age,
            );
            let (mut pose, motion) = integrated.proposal();
            if matches!(body.guidance, VectorGuidance::Waypoints(_)) {
                pose.layer = Layer::Air;
                pose.surface_id = 0;
            }
            body.motion = motion;
            if matches!(body.guidance, VectorGuidance::Waypoints(_)) {
                body.ground_facing =
                    vector_motion::vector_facing(body.motion.facing, body.ground_facing);
            }
            let mut update = VectorUpdate {
                entity,
                body,
                old,
                pose,
                reached: integrated.reached(),
                hit: None,
                spawn: control.spawn,
                deferred: false,
                boundary: false,
                boundary_hold: false,
            };
            if matches!(body.guidance, VectorGuidance::Waypoints(_))
                && self.ground_vector_boundary(&mut update)
            {
                update.boundary_hold = true;
            } else if control.sweep {
                let Some(profile) = self
                    .rules
                    .locomotors
                    .get(control.profile.0 as usize)
                    .and_then(|profile| profile.vector_motion.as_ref())
                else {
                    continue;
                };
                let ignored = [entity, control.ignore.unwrap_or(entity)];
                match integrated.sweep(self, update.pose, profile, &ignored, budget, exhausted) {
                    SweepResult::Clear => {}
                    SweepResult::Hit { pose, target, cell } => {
                        update.pose = pose;
                        update.hit = Some((pose, target, cell));
                    }
                    SweepResult::Exhausted => {
                        if update.boundary {
                            scratch.boundaries.push(entity);
                        }
                        if control.spawn {
                            update.body = stored;
                            update.body.spawned = true;
                            update.pose = old;
                            update.reached = false;
                            update.deferred = true;
                        } else {
                            continue;
                        }
                    }
                }
            }
            if !update.boundary_hold
                && (update.body.ground_contact == GroundContactPolicy::HoverClamp
                    || (update.hit.is_some()
                        && matches!(update.body.guidance, VectorGuidance::Waypoints(_))
                        && update.body.ground_contact != GroundContactPolicy::Impact))
            {
                self.classify_ground_vector_contact(&mut update);
            }
            scratch.updates.push(update);
        }
        // Rotated capture is two ascending runs. Rotate them back in linear time.
        if let Some(pivot) = pivot
            && let Some(split) = scratch
                .updates
                .iter()
                .position(|update| update.entity.slot < pivot)
        {
            scratch.updates.rotate_left(split);
        }
        for update in &scratch.updates {
            if self.is_alive_slot(update.entity)
                && let Some(body) = self.entities.vector_bodies.get_mut(update.entity.slot)
            {
                *body = update.body;
            }
        }
        for &entity in &scratch.boundaries {
            self.record_air_boundary(entity);
        }
        for update in &scratch.updates {
            if self.is_alive_slot(update.entity) {
                self.commit_spatial_pose(update.entity, update.pose);
            }
        }
        for &update in &scratch.updates {
            if !self.is_alive_slot(update.entity) {
                continue;
            }
            if update.body.ground_contact == GroundContactPolicy::Impact {
                self.finish_vector_impact(update);
            } else {
                self.finish_ground_vector(update);
            }
        }
        scratch.updates.clear();
        self.vector_scratch = scratch;
        self.drain_vector_events::<TRACE>(phase, frame_derived, fused);
    }
}
