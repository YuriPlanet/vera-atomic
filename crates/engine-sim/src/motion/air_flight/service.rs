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
impl Sim {
    pub(crate) fn service_pose(&self, lease: ServiceLease) -> Option<SpatialPose> {
        let queue = self.rules.queue_managers.get(lease.queue.0 as usize)?;
        let &(dx, dy) = queue.exit_offsets.get(usize::from(lease.index))?;
        let host = self.spatial_pose_slot(lease.host)?;
        let anchor = host.position.cell_floor();
        let position = Position::at_cell_center(CellCoord {
            x: anchor.x.checked_add(dx)?,
            y: anchor.y.checked_add(dy)?,
        });
        Some(SpatialPose {
            position,
            z: SimFixed::from_bits(host.z.to_bits().checked_add(queue.service?.height)?),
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
        for body in &self.entities.vector_bodies.values {
            if let Some(s) = body.service
                && s.host == host
                && s.queue == queue
            {
                taken[s.index as usize] = true;
            }
        }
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
            Some((lease, pose))
        })
    }
    fn alternative_service(&self, entity: SlotHandle, old: ServiceLease) -> Option<ServiceLease> {
        let house = self.owner_slot(entity)?;
        let origin = self.position_slot(entity)?.cell_floor();
        self.slot_handles()
            .filter_map(|host| {
                if host == old.host
                    || self.owner_slot(host) != Some(house)
                    || self.topology_blueprint_pending(host)
                {
                    return None;
                }
                let def = &self.rules.templates()[self.template_slot(host)?.0 as usize];
                let ability = def.abilities.iter().copied().find(|id| {
                    self.rules.abilities[id.0 as usize].queue_manager == Some(old.queue)
                })?;
                let (_, orders, capacity) = self.production_slots(host, ability)?;
                if orders >= capacity {
                    return None;
                }
                let (mut lease, pose) = self.service_vacancies(host, old.queue).next()?;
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
    fn service_order(&self, entity: SlotHandle) -> Option<Position> {
        match self.force_attack_target(entity)? {
            ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                self.position_slot(target)
            }
            ForceTarget::Cell(cell) => Some(Position::at_cell_center(cell)),
        }
    }
    pub(crate) fn service_weapon_ready(&self, entity: SlotHandle) -> bool {
        self.entities
            .vector_bodies
            .get(entity.slot)
            .and_then(|body| body.service)
            .is_none_or(|s| s.phase == ServicePhase::Active && self.service_order(entity).is_some())
    }
    pub(crate) fn advance_services<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        // Snapshot generational handles before a pulse may destroy or replace clients.
        let bodies = &self.entities.vector_bodies;
        let mut clients: Vec<_> = bodies
            .slots
            .iter()
            .zip(&bodies.values)
            .filter_map(|(&slot, b)| {
                b.service.map(|_| SlotHandle {
                    slot,
                    generation: self.entities.generations[slot as usize],
                })
            })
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
            let at_pad = current.position == pad.position;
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
                        .is_some_and(|p| current.z >= p.z)
                    {
                        lease.phase = ServicePhase::Active;
                    }
                }
                ServicePhase::Returning if at_pad => lease.phase = ServicePhase::Landing,
                ServicePhase::Landing if current == pad => {
                    lease.phase = ServicePhase::Parked;
                    lease.due = self.frame.saturating_add(rule.period);
                    self.clear_force_attack(entity);
                }
                _ => {}
            }
            let body = self.entities.vector_bodies.get_mut(entity.slot).unwrap();
            if matches!(lease.phase, ServicePhase::Returning | ServicePhase::Landing)
                && let Some(w) = body.waypoints_mut()
            {
                w.len = 0;
                w.head = 0;
            }
            body.service = Some(lease);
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

        let destination = match lease.phase {
            ServicePhase::Parked => return None,
            ServicePhase::Departing => None,
            ServicePhase::Active => {
                let Some(pos) = self.service_order(entity) else {
                    return Some(control);
                };
                Some(pos)
            }
            ServicePhase::Returning => Some(pad.position),
            ServicePhase::Landing => {
                params.preferred_height = pad.z.to_bits();
                None
            }
        };
        control.ignore = Some(lease.host);
        if let Some(pos) = destination {
            let target = Vector3 {
                x: pos.x.to_bits(),
                y: pos.y.to_bits(),
                z: params.preferred_height,
            };
            params.homing = true;
            params.homing_delay = 0;
            params.homing_altitude_enabled = false;
            if lease.phase == ServicePhase::Returning {
                // Final alignment is a point approach, not a circling course.
                params.turn_rate = 0;
                params.min_speed = 0;
            }
            control.target = Some(target);
        } else {
            control.target = None;
            params.min_speed = 0;
            params.acceleration = 0;
            control.vector.velocity = Vector3::default();
            control.vector.facing = Vector3::default();
        }
        Some(control)
    }
}
