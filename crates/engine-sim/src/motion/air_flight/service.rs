// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! An assigned exit remains claimed while its product is away. Pending
//! claims are the existing entity queue orders, never a second order book.
use super::*;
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ServiceTask {
    Parked,
    Departing { aim: Option<Position> },
    Active { aim: Option<Position> },
    Returning { pad: SpatialPose },
    Landing { pad: SpatialPose, facing: u16 },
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
            self.service_releases.push((lease.host, lease.index));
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
            self.service_releases.push((old.host, old.index));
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
        // Preserve the host's sub-cell displacement at the same snapshot
        // as the aircraft. Offsets are integral cells plus local Q32.32.
        let (x, y, z) = queue.service?.offset;
        let shift = |base: SimFixed, cells: i32, local: i64| {
            base.to_bits()
                .checked_add(i64::from(cells) << 32)?
                .checked_add(local)
                .map(SimFixed::from_bits)
        };
        Some(SpatialPose {
            position: Position {
                x: shift(host.position.x, dx, x)?,
                y: shift(host.position.y, dy, y)?,
            },
            z: SimFixed::from_bits(host.z.to_bits().checked_add(z)?),
            layer: Layer::Air,
            surface_id: 0,
        })
    }
    pub(super) fn update_parked_pose(&mut self, entity: SlotHandle, pose: SpatialPose) {
        let slot = entity.slot as usize;
        if self.stored_spatial_pose(slot) == pose {
            return;
        }
        if self.is_spatial(entity) {
            self.commit_spatial_pose(entity, pose);
        } else {
            self.entities.positions[slot] = pose.position;
            self.entities.heights[slot] = pose.z;
            self.entities.layers[slot] = pose.layer;
            self.entities.surfaces[slot] = pose.surface_id;
        }
    }
    pub(super) fn sync_service_presence(
        &mut self,
        entity: SlotHandle,
        old: ServicePhase,
        new: ServicePhase,
    ) {
        let off_map = self
            .entities
            .vector_bodies
            .get(entity.slot)
            .and_then(|body| body.service)
            .and_then(|lease| self.rules.queue_managers.get(lease.queue.0 as usize))
            .and_then(|queue| queue.service)
            .is_some_and(|service| service.off_map);
        if !off_map {
            return;
        }
        if old == ServicePhase::Parked && new != ServicePhase::Parked {
            self.insert_spatial_membership(entity);
        } else if old != ServicePhase::Parked && new == ServicePhase::Parked {
            self.remove_spatial_membership(entity);
        }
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

    pub(super) fn alternative_service(
        &self,
        entity: SlotHandle,
        old: ServiceLease,
    ) -> Option<ServiceLease> {
        let house = self.owner_slot(entity)?;
        let origin = self.position_slot(entity)?.cell_floor();
        // Within this search nothing can acquire a lease. A house queue has
        // one capacity per ability across all its sites. Drop these answers
        // before the next client competes for the remaining places.
        let shared =
            self.rules.queue_managers[old.queue.0 as usize].scope == engine_schema::Scope::House;
        if self.rules.queue_managers[old.queue.0 as usize]
            .service?
            .vacancy_delay
            .is_some()
        {
            // A reserved exit may only accept the request bound to its own vacancy.
            return None;
        }
        let mut room_by_ability = Vec::new();
        self.service_hosts()
            .filter(|&host| self.owner_slot(host) == Some(house))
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
    /// Reads the ordered destination only after its authorization check. Budget
    /// exhaustion defers the query rather than turning it into a cancellation.
    pub(super) fn service_order(
        &self,
        entity: SlotHandle,
        budget: &mut usize,
    ) -> Result<Option<Position>, ()> {
        let Some(target) = self.force_attack_target(entity) else {
            return Ok(None);
        };
        let result = self.ordered_attack_target_valid(entity, target, budget);
        if result != Ok(true) {
            return result.map(|_| None);
        }
        let position = match target {
            ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                self.position_slot(target)
            }
            ForceTarget::Cell(cell) => Some(Position::at_cell_center(cell)),
            ForceTarget::Surface(target) => Some(target.position),
        };
        Ok(position)
    }
    pub(crate) fn service_weapon_ready(&self, entity: SlotHandle, budget: &mut usize) -> bool {
        let Some(body) = self.entities.vector_bodies.get(entity.slot) else {
            return true;
        };
        let Some(lease) = body.service else {
            return true;
        };
        let Some(target) = self.service_order(entity, budget).ok().flatten() else {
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
        self.settle_service_releases();
        // One membership bit per slot, already in stable arbitration order.
        let hosts: Vec<_> = self.service_hosts().collect();
        for host in hosts {
            if self.is_alive_slot(host) {
                self.process_service_host(host);
            }
        }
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
            let mut budget = self.area_work_remaining;
            let checked = self.service_order(entity, &mut budget);
            self.area_work_remaining = budget;
            let order = match checked {
                Ok(order) => order,
                Err(()) => continue,
            };
            let has_order = body.waypoints().is_some_and(|p| p.head < p.len) || order.is_some();
            let operating = self.weapon_operations(entity).next().is_some();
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
                self.cancel_weapon_operations(entity);
            }
            let Some(pad) = self.service_pose(lease) else {
                continue;
            };
            let current = self.stored_spatial_pose(entity.slot as usize);
            let old_phase = lease.phase;
            let rule = self.rules.queue_managers[lease.queue.0 as usize]
                .service
                .unwrap();
            let resource = &self.rules.counters()[rule.resource.0 as usize];
            let level = self
                .counter_slot(SlotTarget::Entity(entity), rule.resource)
                .unwrap_or(resource.min);
            let ready = level > resource.min;
            let full = level == resource.max;
            let template = self.template_slot(entity);
            let max_hp = template
                .and_then(|t| self.rules.templates()[t.0 as usize].max_hp)
                .unwrap_or(0);
            let hp = self.entities.health.get(entity.slot).copied().unwrap_or(0);
            let damaged = max_hp > 0 && hp < max_hp;
            let maintain_full = rule.maintain_full;
            let needs_maintenance = maintain_full && (!full || damaged);
            let at_pad = current.position == pad.position
                || (lease.phase == ServicePhase::Returning
                    && policy.is_some_and(|p| {
                        p.guidance == engine_schema::FlightGuidance::Course
                            && course::horizontal_distance(current.position, pad.position)
                                <= p.approach_tolerance
                    }));
            let mut pulse = false;
            match lease.phase {
                ServicePhase::Parked if maintain_full && (lease.due != 0 || needs_maintenance) => {
                    if lease.due == 0 {
                        lease.due = self.frame.saturating_add(rule.period);
                    } else if self.frame >= lease.due {
                        pulse = needs_maintenance;
                        lease.due = 0;
                    }
                }
                ServicePhase::Parked
                    if ready
                        && has_order
                        && !needs_maintenance
                        && (!maintain_full || lease.due == 0) =>
                {
                    lease.phase = ServicePhase::Departing;
                    lease.due = 0;
                }
                ServicePhase::Parked if !full && !maintain_full => {
                    if lease.due == 0 {
                        lease.due = self.frame.saturating_add(rule.period);
                    } else if self.frame >= lease.due {
                        pulse = true;
                        lease.due = self.frame.saturating_add(rule.period);
                    }
                }
                ServicePhase::Parked => lease.due = 0,
                ServicePhase::Active | ServicePhase::Departing
                    if (!ready && !operating) || !has_order =>
                {
                    self.clear_force_attack(entity);
                    self.cancel_weapon_operations(entity);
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
                _ => {}
            }
            if lease.phase == ServicePhase::Parked {
                self.update_parked_pose(entity, pad);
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
            self.sync_service_presence(entity, old_phase, lease.phase);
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
        self.settle_service_releases();
    }
    /// Compare both poses after movement. A moving pad can be one step
    /// ahead again by the time the next service tick starts.
    pub(crate) fn finish_service_contact(&mut self, entity: SlotHandle) {
        if !self.is_alive_slot(entity) {
            return;
        }
        let Some(body) = self.entities.vector_bodies.get(entity.slot) else {
            return;
        };
        let Some(mut lease) = body.service.filter(|l| l.phase == ServicePhase::Landing) else {
            return;
        };
        if self.owner_slot(lease.host) != self.owner_slot(entity)
            || self.service_pose(lease) != Some(self.stored_spatial_pose(entity.slot as usize))
            || body.motion.facing != vector_motion::facing_vector(self.service_facing(lease))
        {
            return;
        }
        let rule = self.rules.queue_managers[lease.queue.0 as usize]
            .service
            .unwrap();
        lease.phase = ServicePhase::Parked;
        // Full maintenance starts at touchdown, independent of spatial membership.
        lease.due = if rule.maintain_full {
            self.frame.saturating_add(rule.period)
        } else {
            0
        };
        self.entities.bind_service(entity, lease);
        self.sync_service_presence(entity, ServicePhase::Landing, ServicePhase::Parked);
    }

    pub(super) fn service_task(
        &self,
        entity: SlotHandle,
        lease: ServiceLease,
        budget: &mut usize,
    ) -> Result<Option<ServiceTask>, ()> {
        Ok(match lease.phase {
            ServicePhase::Parked => Some(ServiceTask::Parked),
            ServicePhase::Departing | ServicePhase::Active => {
                let order = self.service_order(entity, budget)?;
                let aim = order.or_else(|| {
                    let w = self.entities.vector_bodies.get(entity.slot)?.waypoints()?;
                    (w.head < w.len).then(|| Position::at_cell_center(w.points[w.head as usize]))
                });
                Some(if lease.phase == ServicePhase::Departing {
                    ServiceTask::Departing { aim }
                } else {
                    ServiceTask::Active { aim }
                })
            }
            ServicePhase::Returning => self
                .service_pose(lease)
                .map(|pad| ServiceTask::Returning { pad }),
            ServicePhase::Landing => self.service_pose(lease).map(|pad| ServiceTask::Landing {
                pad,
                facing: self.service_facing(lease),
            }),
        })
    }
}
