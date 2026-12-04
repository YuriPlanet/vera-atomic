// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::events::{Bucket, Event};
use crate::vector_collision::SweepResult;
use crate::vector_motion::VectorState;

impl Sim {
    /// Advances flights present before auto weapons run. New shots start next frame.
    #[cfg(test)]
    pub(crate) fn advance_projectiles<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        self.advance_projectiles_with_collision::<TRACE>(
            frame_derived,
            fused,
            &mut 65_536,
            &mut false,
        );
    }

    pub(crate) fn advance_projectiles_with_collision<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
        collision_budget: &mut usize,
        collision_exhausted: &mut bool,
    ) {
        let mut updates = std::mem::take(&mut self.projectile_updates);
        updates.clear();
        let count = self.entities.projectiles.slots.len();
        let has_collision = |index: usize| {
            let slot = self.entities.projectiles.slots[index];
            let flight = self.entities.projectiles.values[index];
            if flight.terminal {
                return false;
            }
            let def = &self.rules.templates()[self.entities.templates[slot as usize].0 as usize];
            def.locomotor
                .and_then(|id| self.rules.locomotors.get(id.0 as usize))
                .and_then(|locomotor| locomotor.vector_motion.as_ref())
                .is_some_and(|profile| {
                    profile.blocked_by_terrain || !profile.blocked_by_tags.is_empty()
                })
        };
        let mut collision_order: Vec<usize> =
            (0..count).filter(|&index| has_collision(index)).collect();
        if !collision_order.is_empty() {
            collision_order.sort_unstable_by_key(|&index| self.entities.projectiles.slots[index]);
            let start = (self.frame % collision_order.len() as u64) as usize;
            collision_order.rotate_left(start);
        }
        let no_collisions = collision_order.is_empty();
        updates.extend(
            self.entities
                .projectiles
                .slots
                .iter()
                .zip(&self.entities.projectiles.values)
                .map(|(&slot, &flight)| FlightUpdate {
                    entity: SlotHandle {
                        slot,
                        generation: self.entities.generations[slot as usize],
                    },
                    flight,
                    next: self.stored_spatial_pose(slot as usize),
                    spawn: false,
                    arrived: false,
                    collision: None,
                    event: FlightEvent::None,
                    event_frame: 0,
                }),
        );
        let order = collision_order
            .into_iter()
            .chain((0..count).filter(|&index| no_collisions || !has_collision(index)));
        for index in order {
            let slot = self.entities.projectiles.slots[index];
            let stored_flight = self.entities.projectiles.values[index];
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
                .vector_motion
                .as_ref()
                .expect("projectile profile");
            if !flight.terminal {
                flight.age = flight.age.saturating_add(1);
            }
            if !flight.terminal
                && profile.homing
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
            let motion = VectorState::from_pose(current, flight.motion);
            let params = if flight.terminal {
                None
            } else {
                let locomotor =
                    &self.rules.locomotors[def.locomotor.expect("projectile locomotor").0 as usize];
                let mut params = VectorParams::from_locomotor(locomotor);
                if params.homing_altitude > 0 {
                    params.homing_altitude = params
                        .homing_altitude
                        .saturating_add(flight.origin_z.to_bits());
                }
                if params.lift_rate > 0 {
                    params.preferred_height = params.preferred_height.saturating_add(
                        self.terrain_z(current.position)
                            .unwrap_or(SimFixed::from_bits(0))
                            .to_bits(),
                    );
                }
                Some(params)
            };
            let mut body = vector_body::Body::advance(
                current,
                motion,
                params,
                Some(vector(flight.aim, flight.aim_z)),
                flight.age,
            );
            let mut collision = None;
            let mut deferred = false;
            if !flight.terminal {
                let proposed = body.pose();
                match body.sweep(
                    self,
                    proposed,
                    profile,
                    &[entity, flight.source],
                    collision_budget,
                    collision_exhausted,
                ) {
                    SweepResult::Clear => {}
                    SweepResult::Hit { pose, target, cell } => {
                        flight.aim = pose.position;
                        flight.aim_z = pose.z;
                        flight.impact_cell = Some(cell);
                        collision = Some(target);
                    }
                    SweepResult::Exhausted => {
                        flight = stored_flight;
                        flight.spawned = true;
                        body = vector_body::Body::advance(
                            current,
                            VectorState::from_pose(current, flight.motion),
                            None,
                            None,
                            flight.age,
                        );
                        deferred = true;
                    }
                }
            }
            let (next, motion) = body.proposal();
            flight.motion = motion;
            let arrived = body.reached() || collision.is_some();
            let expired =
                !deferred && !flight.terminal && !arrived && flight.age >= profile.lifetime;
            flight.terminal |= arrived || expired;
            flight.arrival_pending |= arrived;
            flight.timeout_pending |= expired;
            if arrived {
                flight.arrival_at = self.frame;
            }
            if expired {
                flight.timeout_at = self.frame;
            }
            updates[index] = FlightUpdate {
                entity,
                flight,
                next,
                spawn,
                arrived,
                collision,
                event: FlightEvent::None,
                event_frame: 0,
            };
        }
        // Every flight above reads one world snapshot. Publish all movement
        // before any spawn or arrival event can change another projectile.
        for (stored, update) in self.entities.projectiles.values.iter_mut().zip(&updates) {
            *stored = update.flight;
        }
        for update in &updates {
            self.commit_spatial_pose(update.entity, update.next);
        }
        // Reuse the flight update buffer as a bounded root queue. Older
        // deferred roots precede newer ones; equal-frame roots use slot order.
        let motion_count = updates.len();
        for index in 0..motion_count {
            let update = updates[index];
            if update.spawn {
                updates.push(FlightUpdate {
                    event: FlightEvent::Spawn,
                    event_frame: self.frame,
                    ..update
                });
            }
            if update.flight.arrival_pending {
                updates.push(FlightUpdate {
                    event: FlightEvent::Reach,
                    event_frame: update.flight.arrival_at,
                    ..update
                });
            }
            if update.flight.timeout_pending {
                updates.push(FlightUpdate {
                    event: FlightEvent::Timeout,
                    event_frame: update.flight.timeout_at,
                    ..update
                });
            }
        }
        updates.retain(|update| !matches!(update.event, FlightEvent::None));
        updates.sort_unstable_by_key(|update| {
            let kind = match update.event {
                FlightEvent::Spawn => 0_u8,
                FlightEvent::Reach => 1,
                FlightEvent::Timeout => 2,
                FlightEvent::None => unreachable!(),
            };
            (update.event_frame, update.entity.slot, kind)
        });
        for update in updates.drain(..) {
            let entity = update.entity;
            if !self.is_alive_slot(entity) {
                continue;
            }
            let Some(mut flight) = self.entities.projectiles.get(entity.slot).copied() else {
                continue;
            };
            match update.event {
                FlightEvent::None => unreachable!(),
                FlightEvent::Spawn => {
                    if !*fused {
                        self.drain::<TRACE>(
                            Event {
                                bucket: Some(Bucket::Spawn),
                                subject: SlotTarget::Entity(entity),
                                source: Some(flight.source),
                                caster_house: Some(flight.caster_house),
                                target: flight.target,
                                target_cell: flight
                                    .target
                                    .is_none()
                                    .then(|| flight.aim.cell_floor()),
                                depth: 0,
                                sequence_parent: None,
                            },
                            &[],
                            frame_derived,
                            fused,
                        );
                    }
                }
                FlightEvent::Reach => {
                    if !flight.arrival_pending {
                        continue;
                    }
                    if update.arrived {
                        flight.impact_target = update.collision.unwrap_or_else(|| {
                            flight.target.filter(|&target| {
                                self.spatial_pose_slot(target).is_some_and(|pose| {
                                    pose.position.cell_floor() == flight.aim.cell_floor()
                                        && (!(flight.target_was_air || pose.layer == Layer::Air)
                                            || pose.z == flight.aim_z)
                                })
                            })
                        });
                        self.entities
                            .projectiles
                            .get_mut(entity.slot)
                            .expect("live flight")
                            .impact_target = flight.impact_target;
                        if self.presentation.is_some() {
                            self.record_presentation(PresentationEvent::ProjectileArrived {
                                projectile: self.registry.id(entity).expect("live projectile"),
                                template: self.entities.templates[entity.slot as usize],
                                pose: self
                                    .spatial_pose_slot(entity)
                                    .expect("live projectile pose"),
                                target: flight
                                    .impact_target
                                    .and_then(|target| self.registry.id(target)),
                            });
                        }
                    }
                    if !*fused {
                        // A started root can have committed descendants before
                        // a fuse. Clear first and never replay that root.
                        self.entities
                            .projectiles
                            .get_mut(entity.slot)
                            .expect("live flight")
                            .arrival_pending = false;
                        self.drain::<TRACE>(
                            Event {
                                bucket: Some(Bucket::ReachTarget),
                                subject: SlotTarget::Entity(entity),
                                source: Some(flight.source),
                                caster_house: Some(flight.caster_house),
                                target: flight.impact_target,
                                target_cell: flight.impact_cell.or_else(|| {
                                    flight.target.is_none().then(|| flight.aim.cell_floor())
                                }),
                                depth: 0,
                                sequence_parent: None,
                            },
                            &[],
                            frame_derived,
                            fused,
                        );
                    }
                }
                FlightEvent::Timeout => {
                    if !flight.timeout_pending || *fused {
                        continue;
                    }
                    self.entities
                        .projectiles
                        .get_mut(entity.slot)
                        .expect("live flight")
                        .timeout_pending = false;
                    self.drain::<TRACE>(
                        Event {
                            bucket: Some(Bucket::MotionTimeout),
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
            }
        }
        self.projectile_updates = updates;
    }
}
