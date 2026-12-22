// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! An assigned exit remains claimed while its product is away. Pending
//! claims are the existing entity queue orders, never a second order book.
use super::*;
use crate::vector_body::VectorControl;
use crate::weapons::ForceTarget;
use engine_schema::QueueManagerId;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum ServicePhase {
    Parked,
    Departing,
    Active,
    Returning,
    Landing,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct ServiceLease {
    pub host: SlotHandle,
    pub queue: QueueManagerId,
    pub index: u16,
    pub phase: ServicePhase,
    pub due: u64,
}
impl crate::storage::EntityStore {
    fn unlink_service(&mut self, entity: SlotHandle, host: SlotHandle) {
        if let Some(clients) = self.service_clients.get_mut(host.slot) {
            clients.retain(|&client| client != entity);
            if clients.is_empty() {
                self.service_clients.remove(host.slot);
            }
        }
    }

    pub(crate) fn retire_vector_body(&mut self, entity: SlotHandle) {
        if let Some(lease) = self
            .vector_bodies
            .remove(entity.slot)
            .and_then(|b| b.service)
        {
            self.unlink_service(entity, lease.host);
        }
    }

    pub(crate) fn bind_service(&mut self, entity: SlotHandle, lease: ServiceLease) {
        let previous = self
            .vector_bodies
            .get_mut(entity.slot)
            .expect("validated service client")
            .service
            .replace(lease);
        if let Some(old) = previous {
            if old.host == lease.host {
                return;
            }
            self.unlink_service(entity, old.host);
        }
        if let Some(clients) = self.service_clients.get_mut(lease.host.slot) {
            clients.push(entity);
        } else {
            self.service_clients.insert(lease.host.slot, vec![entity]);
        }
    }
}

impl Sim {
    pub(crate) fn service_facing(&self, lease: ServiceLease) -> u16 {
        self.rules.queue_managers[lease.queue.0 as usize]
            .service
            .and_then(|rule| rule.facing)
            .or_else(|| self.facing_slot(lease.host))
            .unwrap_or_default()
    }

    pub(crate) fn service_pose(&self, lease: ServiceLease) -> Option<SpatialPose> {
        let queue = self.rules.queue_managers.get(lease.queue.0 as usize)?;
        let &(dx, dy) = queue.exit_offsets.get(usize::from(lease.index))?;
        let host = self.spatial_pose_slot(lease.host)?;
        let anchor = host.position.cell_floor();
        let position = Position::at_cell_center(CellCoord {
            x: anchor.x.checked_add(dx)?,
            y: anchor.y.checked_add(dy)?,
        });
        let (x, y, z) = queue.service?.offset;
        Some(SpatialPose {
            position: Position {
                x: SimFixed::from_bits(position.x.to_bits().checked_add(x)?),
                y: SimFixed::from_bits(position.y.to_bits().checked_add(y)?),
            },
            z: SimFixed::from_bits(host.z.to_bits().checked_add(z)?),
            layer: Layer::Air,
            surface_id: 0,
        })
    }
    pub(crate) fn service_vacancies(
        &self,
        host: SlotHandle,
        queue: QueueManagerId,
    ) -> impl Iterator<Item = (ServiceLease, SpatialPose)> + '_ {
        let manager = &self.rules.queue_managers[queue.0 as usize];
        let mut taken = [false; 256];
        for &client in self
            .entities
            .service_clients
            .get(host.slot)
            .into_iter()
            .flatten()
        {
            if let Some(s) = self
                .entities
                .vector_bodies
                .get(client.slot)
                .and_then(|b| b.service)
                && s.host == host
                && s.queue == queue
            {
                taken[s.index as usize] = true;
            }
        }
        let allowed = self.exit_surface_filter(host);
        (0..manager.exit_offsets.len()).filter_map(move |i| {
            if taken[i] || self.topology_blueprint_pending(host) {
                return None;
            }
            let lease = ServiceLease {
                host,
                queue,
                index: i as u16,
                phase: ServicePhase::Parked,
                due: 0,
            };
            let pose = self.service_pose(lease)?;
            self.terrain_z(pose.position)?;
            allowed(pose.position.cell_floor()).then_some((lease, pose))
        })
    }
    fn alternative_service(&self, entity: SlotHandle, old: ServiceLease) -> Option<ServiceLease> {
        let house = self.owner_slot(entity)?;
        let origin = self.position_slot(entity)?.cell_floor();
        // Within this search nothing can acquire a lease. A house queue has
        // one capacity per ability across all its sites. Drop these answers
        // before the next client competes for the remaining places.
        let shared =
            self.rules.queue_managers[old.queue.0 as usize].scope == engine_schema::Scope::House;
        let mut room_by_ability = Vec::new();
        self.service_hosts(house)
            .filter_map(|host| {
                if host == old.host || self.topology_blueprint_pending(host) {
                    return None;
                }
                let def = &self.rules.templates()[self.template_slot(host)?.0 as usize];
                let ability = def.abilities.iter().copied().find(|id| {
                    self.rules.abilities[id.0 as usize].queue_manager == Some(old.queue)
                })?;
                let (mut lease, pose) = self.service_vacancies(host, old.queue).next()?;
                let room = || {
                    self.production_slots(host, ability)
                        .is_some_and(|(_, orders, capacity)| orders < capacity)
                };
                let eligible = if shared {
                    let index = ability.0 as usize;
                    if room_by_ability.len() <= index {
                        room_by_ability.resize(index + 1, None);
                    }
                    *room_by_ability[index].get_or_insert_with(room)
                } else {
                    room()
                };
                if !eligible {
                    return None;
                }
                lease.phase = ServicePhase::Returning;
                let dest = pose.position.cell_floor();
                let d = u64::from(origin.x.abs_diff(dest.x))
                    .pow(2)
                    .saturating_add(u64::from(origin.y.abs_diff(dest.y)).pow(2));
                Some((d, host.slot, lease))
            })
            .min_by_key(|&(d, slot, _)| (d, slot))
            .map(|(_, _, lease)| lease)
    }
    pub(super) fn service_order(&self, entity: SlotHandle) -> Option<Position> {
        match self.force_attack_target(entity)? {
            ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                self.position_slot(target)
            }
            ForceTarget::Cell(cell) => Some(Position::at_cell_center(cell)),
            ForceTarget::Surface(target) => Some(target.position),
        }
    }
    pub(crate) fn service_weapon_ready(&self, entity: SlotHandle) -> bool {
        let Some(body) = self.entities.vector_bodies.get(entity.slot) else {
            return true;
        };
        let Some(lease) = body.service else {
            return true;
        };
        let Some(target) = self.service_order(entity) else {
            return false;
        };
        if lease.phase != ServicePhase::Active {
            return false;
        }
        let profile = &self.rules.locomotors[body.profile.0 as usize];
        let Some(motion) = profile.vector_motion.as_ref() else {
            return false;
        };
        let Some(current) = self.position_slot(entity) else {
            return false;
        };
        let xy = |p: Position| Vector3 {
            x: p.x.to_bits(),
            y: p.y.to_bits(),
            z: 0,
        };
        motion.flight.guidance != engine_schema::FlightGuidance::Course
            || current == target
            || course::alignment(
                body.motion.facing,
                vector_motion::direction(xy(current), xy(target)),
            ) >= motion.flight.approach_alignment
    }
    pub(crate) fn advance_services<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        // Snapshot generational handles before a pulse may destroy or replace clients.
        let mut clients: Vec<_> = self
            .entities
            .service_clients
            .values
            .iter()
            .flatten()
            .copied()
            .collect();
        clients.sort_unstable();
        for entity in clients {
            if !self.is_alive_slot(entity) {
                continue;
            }
            let Some(body) = self.entities.vector_bodies.get(entity.slot) else {
                continue;
            };
            let Some(mut lease) = body.service else {
                continue;
            };
            let policy = self.rules.locomotors[body.profile.0 as usize]
                .vector_motion
                .as_ref()
                .map(|profile| profile.flight);
            let body_aligned = lease.phase == ServicePhase::Landing
                && body.motion.facing == vector_motion::facing_vector(self.service_facing(lease));
            let has_order = body.waypoints().is_some_and(|p| p.head < p.len)
                || self.service_order(entity).is_some();
            if self.owner_slot(lease.host) != self.owner_slot(entity)
                || self.topology_blueprint_pending(lease.host)
                || !self.template_slot(lease.host).is_some_and(|id| {
                    self.rules.templates()[id.0 as usize]
                        .abilities
                        .iter()
                        .any(|a| {
                            self.rules.abilities[a.0 as usize].queue_manager == Some(lease.queue)
                        })
                })
            {
                let replacement = (lease.phase != ServicePhase::Parked)
                    .then(|| self.alternative_service(entity, lease))
                    .flatten();
                let Some(next) = replacement else {
                    self.destroy_entity_with_refund::<TRACE>(entity, false);
                    continue;
                };
                lease = next;
                self.clear_force_attack(entity);
            }
            let Some(pad) = self.service_pose(lease) else {
                continue;
            };
            let current = self.spatial_pose_slot(entity).unwrap();
            let rule = self.rules.queue_managers[lease.queue.0 as usize]
                .service
                .unwrap();
            let resource = &self.rules.counters()[rule.resource.0 as usize];
            let level = self
                .counter_slot(SlotTarget::Entity(entity), rule.resource)
                .unwrap_or(resource.min);
            let ready = level > resource.min;
            let full = level == resource.max;
            let at_pad = current.position == pad.position
                || (lease.phase == ServicePhase::Returning
                    && policy.is_some_and(|p| {
                        p.guidance == engine_schema::FlightGuidance::Course
                            && horizontal_distance(current.position, pad.position)
                                <= p.approach_tolerance
                    }));
            let mut pulse = false;
            match lease.phase {
                ServicePhase::Parked if ready && has_order => {
                    lease.phase = ServicePhase::Departing;
                    lease.due = 0;
                }
                ServicePhase::Parked if !full => {
                    if lease.due == 0 {
                        lease.due = self.frame.saturating_add(rule.period);
                    } else if self.frame >= lease.due {
                        pulse = true;
                        lease.due = self.frame.saturating_add(rule.period);
                    }
                }
                ServicePhase::Parked => lease.due = 0,
                ServicePhase::Active | ServicePhase::Departing if !ready || !has_order => {
                    self.clear_force_attack(entity);
                    lease.phase = ServicePhase::Returning;
                }
                ServicePhase::Departing => {
                    if self
                        .template_slot(entity)
                        .and_then(|t| self.air_spawn_pose(t, current.position))
                        .is_some_and(|p| {
                            // Once clear of the launch surface the same course
                            // controller can acquire waypoints and attack targets.
                            i128::from(current.z.to_bits()) * 2
                                >= i128::from(pad.z.to_bits()) + i128::from(p.z.to_bits())
                        })
                    {
                        lease.phase = ServicePhase::Active;
                    }
                }
                ServicePhase::Returning | ServicePhase::Landing if ready && has_order => {
                    lease.phase = ServicePhase::Departing;
                }
                ServicePhase::Returning if at_pad => lease.phase = ServicePhase::Landing,
                ServicePhase::Landing if current == pad && body_aligned => {
                    lease.phase = ServicePhase::Parked;
                    lease.due = self.frame.saturating_add(rule.period);
                    self.clear_force_attack(entity);
                }
                _ => {}
            }
            let parked = (lease.phase == ServicePhase::Parked).then(|| self.service_facing(lease));
            let body = self.entities.vector_bodies.get_mut(entity.slot).unwrap();
            if let Some(yaw) = parked {
                body.ground_facing = yaw;
            }
            if matches!(lease.phase, ServicePhase::Returning | ServicePhase::Landing)
                && let Some(w) = body.waypoints_mut()
            {
                w.len = 0;
                w.head = 0;
            }
            self.entities.bind_service(entity, lease);
            if pulse {
                self.dispatch_tile_signal::<TRACE>(
                    entity,
                    Some(lease.host),
                    self.owner_slot(entity),
                    rule.pulse,
                    derived,
                    fused,
                );
            }
        }
    }
    pub(super) fn service_control(
        &self,
        entity: SlotHandle,
        lease: ServiceLease,
        mut control: VectorControl,
    ) -> Option<VectorControl> {
        let pad = self.service_pose(lease)?;
        let params = control.params.as_mut()?;
        let body = self.entities.vector_bodies.get(entity.slot)?;
        let flight = self.rules.locomotors[control.profile.0 as usize]
            .vector_motion
            .as_ref()?
            .flight;
        let heading = if control.vector.facing.z == 0 && control.vector.facing != Vector3::default()
        {
            control.vector.facing
        } else {
            vector_motion::facing_vector(body.ground_facing)
        };
        control.vector.facing = heading;

        let order = self.service_order(entity);
        let aim = order.or_else(|| {
            let w = body.waypoints()?;
            (w.head < w.len).then(|| Position::at_cell_center(w.points[w.head as usize]))
        });
        let destination = match lease.phase {
            ServicePhase::Parked => return None,
            ServicePhase::Departing => None,
            ServicePhase::Active => aim,
            ServicePhase::Returning => Some(pad.position),
            ServicePhase::Landing => {
                params.preferred_height = pad.z.to_bits();
                None
            }
        };
        control.ignore = Some(lease.host);
        let current = self.position_slot(entity)?;
        if let Some(pos) = destination.filter(|&p| p != current) {
            let target = Vector3 {
                x: pos.x.to_bits(),
                y: pos.y.to_bits(),
                z: control.vector.position.z,
            };
            params.homing = true;
            params.homing_delay = 0;
            params.homing_altitude_enabled = false;
            // Keep vertical lift independent of horizontal interception. A
            // point inside the turn circle requires a slower inbound leg.
            if flight.guidance == engine_schema::FlightGuidance::Course {
                // Vertical climb is not forward momentum.
                control.vector.velocity.z = 0;
                if lease.phase == ServicePhase::Returning && params.thrust > 0 {
                    let distance = horizontal_distance(current, pos);
                    // Bound the speed to what can be stopped over the remaining run.
                    let limit = (2u128 * distance as u128 * params.thrust as u128)
                        .isqrt()
                        .min(i64::MAX as u128) as i64;
                    params.speed_per_tick = params.speed_per_tick.min(limit.max(1));
                    params.min_speed_per_tick =
                        params.min_speed_per_tick.min(params.speed_per_tick);
                }
                course::approach(&flight, control.vector, target, params);
            }
            control.target = Some(target);
        } else {
            control.target = None;
            params.min_speed_per_tick = 0;
            let slide_speed = if params.thrust > 0 {
                params.thrust.min(params.speed_per_tick)
            } else {
                params.speed_per_tick
            };
            params.thrust = 0;
            control.vector.velocity = Vector3::default();
            let desired = if lease.phase == ServicePhase::Landing {
                // Capture is a disk. Finish the short slide under the same
                // swept integration as the descent, never snap to a pad.
                let delta = horizontal_delta(current, pad.position);
                let distance = vector_motion::magnitude(delta);
                control.vector.velocity = if distance <= slide_speed {
                    delta
                } else {
                    vector_motion::scale(
                        vector_motion::direction(Vector3::default(), delta),
                        slide_speed,
                    )
                };
                vector_motion::facing_vector(self.service_facing(lease))
            } else if let Some(p) = aim.filter(|&p| p != current) {
                vector_motion::direction(
                    control.vector.position,
                    Vector3 {
                        x: p.x.to_bits(),
                        y: p.y.to_bits(),
                        z: control.vector.position.z,
                    },
                )
            } else {
                heading
            };
            control.vector.facing = vector_motion::steer(heading, desired, params);
            params.homing = true;
            params.homing_delay = 0;
        }
        Some(control)
    }
}

fn horizontal_delta(from: Position, to: Position) -> Vector3 {
    Vector3 {
        x: to.x.to_bits().saturating_sub(from.x.to_bits()),
        y: to.y.to_bits().saturating_sub(from.y.to_bits()),
        z: 0,
    }
}
fn horizontal_distance(from: Position, to: Position) -> i64 {
    vector_motion::magnitude(horizontal_delta(from, to))
}
