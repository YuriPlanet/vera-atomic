// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::SurfaceNode;

impl Sim {
    fn vector_hit_contact(
        &self,
        pose: SpatialPose,
        cell: CellCoord,
        surface: ContactSurface,
    ) -> Option<SurfaceTarget> {
        let map = self.map.as_deref()?;
        match surface {
            ContactSurface::Map(node) => {
                map.surface_cell(node)?;
                Some(SurfaceTarget {
                    node,
                    position: snapshot_position(pose.position, node.cell),
                })
            }
            ContactSurface::Entity(target) => {
                let target_pose = self.spatial_pose_slot(target)?;
                if target_pose.layer != Layer::Ground {
                    return None;
                }
                let node = SurfaceNode {
                    surface: engine_map::SurfaceId(target_pose.surface_id),
                    cell,
                };
                let node = if map.surface_cell(node).is_some() {
                    node
                } else {
                    let cell = target_pose.position.cell_floor();
                    SurfaceNode {
                        surface: engine_map::SurfaceId(target_pose.surface_id),
                        cell,
                    }
                };
                map.surface_cell(node)?;
                Some(SurfaceTarget {
                    node,
                    position: snapshot_position(pose.position, node.cell),
                })
            }
        }
    }

    pub(crate) fn vector_phase_present(&self, phase: MotionPhase) -> bool {
        self.entities
            .vector_bodies
            .slots
            .iter()
            .zip(&self.entities.vector_bodies.values)
            .any(|(_, body)| body.phase == phase)
    }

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
            self.advance_services::<TRACE>(frame_derived, fused);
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
                    let Some(control) = self.prepare_point_guidance(entity, &mut body, old, budget)
                    else {
                        *exhausted = true;
                        continue;
                    };
                    Some(control)
                }
                VectorGuidance::Inertial | VectorGuidance::Waypoints(_) => {
                    self.prepare_ground_vector(entity, &mut body, old, (budget, exhausted))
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
            // A pad controller owns yaw independently of the final lateral
            // correction. Following that short velocity would flip the nose.
            if body.service.is_some() && control.target.is_none() {
                body.motion.facing = control.vector.facing;
            }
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
                hit_contact: None,
                support: None,
                desired_altitude: control
                    .target
                    .filter(|_| body.service.is_none())
                    .map(|target| target.z)
                    .or_else(|| {
                        control
                            .params
                            .as_ref()
                            .map(|params| params.preferred_height)
                    }),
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
                let support_entity = (phase == MotionPhase::Body
                    && body.ground_contact != GroundContactPolicy::Impact
                    && self.map.as_ref().is_some_and(|map| map.has_topology()))
                .then_some(entity);
                match integrated.sweep(
                    self,
                    update.pose,
                    (profile, body.launcher.map(|l| l.origin_z)),
                    (&ignored, support_entity),
                    budget,
                    exhausted,
                ) {
                    SweepResult::Clear => {}
                    SweepResult::Hit {
                        pose,
                        target,
                        cell,
                        surface,
                        ..
                    } => {
                        update.pose = pose;
                        update.hit = Some((pose, target, cell));
                        update.hit_contact = self.vector_hit_contact(pose, cell, surface);
                    }
                    SweepResult::Support { pose, node } => {
                        update.reached =
                            support_preserves_arrival(update.reached, update.pose, pose);
                        update.pose = pose;
                        update.support = Some(node);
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
            if matches!(body.guidance, VectorGuidance::TrackEntity(_)) {
                self.classify_intercept(stored, &mut update);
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
                if update.body.service.is_some() {
                    self.finish_service_contact(update.entity);
                }
            }
        }
        scratch.updates.clear();
        self.vector_scratch = scratch;
        self.drain_vector_events::<TRACE>(phase, frame_derived, fused);
    }
}

fn snapshot_position(position: Position, cell: CellCoord) -> Position {
    if position.cell_floor() == cell {
        return position;
    }
    let clamp = |value: SimFixed, coordinate: i32| {
        let low = i64::from(coordinate) << 32;
        let high = low + (1_i64 << 32) - 1;
        SimFixed::from_bits(value.to_bits().clamp(low, high))
    };
    Position {
        x: clamp(position.x, cell.x),
        y: clamp(position.y, cell.y),
    }
}

fn support_preserves_arrival(reached: bool, proposal: SpatialPose, contact: SpatialPose) -> bool {
    reached && proposal.position == contact.position && proposal.z == contact.z
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_waypoint_is_not_consumed_but_exact_contact_is() {
        let proposal = SpatialPose {
            position: Position {
                x: SimFixed::from_int(2),
                y: SimFixed::from_int(1),
            },
            z: SimFixed::from_int(2),
            layer: Layer::Air,
            surface_id: 0,
        };
        let earlier = SpatialPose {
            position: Position {
                x: SimFixed::from_int(1),
                ..proposal.position
            },
            ..proposal
        };
        assert!(!support_preserves_arrival(true, proposal, earlier));
        assert!(support_preserves_arrival(true, proposal, proposal));
        assert!(!support_preserves_arrival(false, proposal, proposal));
    }
}
