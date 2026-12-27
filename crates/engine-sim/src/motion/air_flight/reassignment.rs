// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Service-client assignment. Pending applications have no host or exit,
//! so a transfer, an empty site or a reused generation cannot reserve a slot.
use super::*;
use crate::slot_deadline::EntityDeadline;
use engine_schema::QueueManagerId;

#[derive(Clone, Copy, Debug)]
pub(crate) enum ServiceBinding {
    Leased(ServiceLease),
    Waiting {
        assignment: QueueManagerId,
        due: u64,
    },
}

impl VectorBody {
    pub(crate) fn service_lease(&self) -> Option<ServiceLease> {
        match self.service? {
            ServiceBinding::Leased(lease) => Some(lease),
            ServiceBinding::Waiting { .. } => None,
        }
    }
}

impl crate::storage::EntityStore {
    fn release_service(&mut self, entity: SlotHandle, old: ServiceBinding) {
        match old {
            ServiceBinding::Leased(lease) => {
                self.unlink_service(entity, lease.host);
                self.service_releases.push((lease.host, lease.index));
            }
            ServiceBinding::Waiting { .. } => self.service_retries.remove(entity),
        }
    }

    pub(crate) fn retire_vector_body(&mut self, entity: SlotHandle) {
        if let Some(old) = self
            .vector_bodies
            .remove(entity.slot)
            .and_then(|b| b.service)
        {
            self.release_service(entity, old);
        }
    }

    pub(crate) fn bind_service(&mut self, entity: SlotHandle, lease: ServiceLease) {
        let previous = self
            .vector_bodies
            .get_mut(entity.slot)
            .expect("validated service client")
            .service
            .replace(ServiceBinding::Leased(lease));
        if let Some(old) = previous {
            if let ServiceBinding::Leased(s) = old
                && (s.host, s.assignment, s.index) == (lease.host, lease.assignment, lease.index)
            {
                return;
            }
            self.release_service(entity, old);
        }
        self.link_service(entity, lease.host);
    }

    fn wait_for_service(&mut self, entity: SlotHandle, assignment: QueueManagerId, due: u64) {
        let previous = self
            .vector_bodies
            .get_mut(entity.slot)
            .expect("active service client")
            .service
            .replace(ServiceBinding::Waiting { assignment, due });
        if let Some(old) = previous {
            self.release_service(entity, old);
        }
        self.service_retries
            .set(EntityDeadline { owner: entity, due });
    }
}

impl Sim {
    /// Host loss, ownership transfer and removal of a site's ability all revoke
    /// the same logical assignment. Never attach a waiting client to a vacant
    /// generation or send it a service pulse.
    pub(super) fn lose_service<const TRACE: bool>(
        &mut self,
        entity: SlotHandle,
        lease: ServiceLease,
    ) {
        let queue = lease.assignment;
        let rule = self.rules.queue_managers[queue.0 as usize].service.unwrap();
        if lease.phase != ServicePhase::Parked && !rule.dependent {
            self.clear_force_attack(entity);
            self.cancel_weapon_operations(entity);
            if let Some(next) = self.alternative_service(entity, queue, Some(lease.host)) {
                self.entities.bind_service(entity, next);
                return;
            }
            if let Some(delay) = rule.retry_delay {
                self.entities.wait_for_service(
                    entity,
                    queue,
                    self.frame.saturating_add(u64::from(delay)),
                );
                return;
            }
        }
        self.destroy_entity_with_refund::<TRACE>(entity, false);
    }

    /// Earlier deadlines, then smaller live handles, win a contested vacancy.
    /// Defer whole queries on budget exhaustion and keep their original priority.
    pub(super) fn retry_services(&mut self, host_count: usize) {
        let mut unavailable = None;
        for _ in 0..self.entities.service_retries.len() {
            let Some(item) = self
                .entities
                .service_retries
                .head()
                .filter(|d| d.due <= self.frame)
            else {
                break;
            };
            let entity = item.owner;
            let Some(ServiceBinding::Waiting { assignment, due }) = self
                .entities
                .vector_bodies
                .get(entity.slot)
                .and_then(|b| b.service)
                .filter(|_| self.is_alive_slot(entity))
            else {
                self.entities.service_retries.remove(entity);
                continue;
            };
            debug_assert_eq!(item.due, due);
            let key = (self.owner_slot(entity), assignment);
            // No job or installation can create new capacity during this pass.
            if host_count != 0 && unavailable != Some(key) && self.is_spatial(entity) {
                if self.production.reserve_exit_work(host_count).is_err() {
                    break;
                }
                if let Some(mut next) = self.alternative_service(entity, assignment, None) {
                    // Process orders issued while waiting through the ordinary
                    // Active -> Returning transition. An exhausted client must
                    // clear its spent strike before a pulse can arm it again.
                    next.phase = ServicePhase::Active;
                    self.entities.bind_service(entity, next);
                    continue;
                }
                unavailable = Some(key);
            }
            let delay = self.rules.queue_managers[assignment.0 as usize]
                .service
                .unwrap()
                .retry_delay
                .unwrap();
            self.entities.wait_for_service(
                entity,
                assignment,
                self.frame.saturating_add(u64::from(delay)),
            );
        }
    }

    fn alternative_service(
        &self,
        entity: SlotHandle,
        assignment: QueueManagerId,
        excluded: Option<SlotHandle>,
    ) -> Option<ServiceLease> {
        let house = self.owner_slot(entity)?;
        let origin = self.position_slot(entity)?.cell_floor();
        // Within this search nothing can acquire a lease. A house queue has
        // one capacity per ability across all its sites. Drop these answers
        // before the next client competes for the remaining places.
        let shared =
            self.rules.queue_managers[assignment.0 as usize].scope == engine_schema::Scope::House;
        if self.rules.queue_managers[assignment.0 as usize]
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
                if Some(host) == excluded || self.topology_blueprint_pending(host) {
                    return None;
                }
                let def = &self.rules.templates()[self.template_slot(host)?.0 as usize];
                let ability = def.abilities.iter().copied().find(|id| {
                    let def = &self.rules.abilities[id.0 as usize];
                    def.queue_manager == Some(assignment) && def.uses_exits()
                })?;
                let (mut lease, pose) = self.service_vacancies(host, assignment).next()?;
                let room = || self.unreserved_service_exits(host, ability, excluded, 1) != 0;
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
}
