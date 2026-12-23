// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Carrier-side slot replenishment, release scheduling and parked-client dispatch.
use super::*;
use crate::weapons::ForceTarget;
use engine_schema::{QueueManagerId, ServiceDef};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ServiceSlotState {
    pub rebuild_due: Option<u64>,
    // Reverse index derived from live operation triggers. Never an additional order.
    pub in_flight: Option<crate::operation_store::OperationHandle>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ServiceHostState {
    pub queue: u32,
    pub dispatch_due: u64,
    pub release_due: u64,
    pub slots: Vec<ServiceSlotState>,
}

impl Sim {
    pub(crate) fn controlled_service(
        &self,
        host: SlotHandle,
    ) -> Option<(QueueManagerId, ServiceDef)> {
        let template = self.template_slot(host)?;
        self.rules.templates()[template.0 as usize]
            .abilities
            .iter()
            .find_map(|id| {
                let ability = &self.rules.abilities[id.0 as usize];
                ability.produce_entity?;
                let queue = ability.queue_manager?;
                let service = self.rules.queue_managers[queue.0 as usize].service?;
                service.controlled().then_some((queue, service))
            })
    }

    fn service_slot_occupied(&self, host: SlotHandle, queue: QueueManagerId, index: u16) -> bool {
        self.entities
            .service_clients
            .get(host.slot)
            .into_iter()
            .flatten()
            .any(|client| {
                self.is_alive_slot(*client)
                    && self
                        .entities
                        .vector_bodies
                        .get(client.slot)
                        .and_then(|b| b.service)
                        .is_some_and(|lease| {
                            lease.host == host && lease.queue == queue && lease.index == index
                        })
            })
    }

    pub(crate) fn take_service_state(
        &mut self,
        host: SlotHandle,
        queue: QueueManagerId,
    ) -> ServiceHostState {
        let slots = self.rules.queue_managers[queue.0 as usize]
            .exit_offsets
            .len();
        self.entities
            .service_hosts
            .remove(host.slot)
            .filter(|state| state.queue == queue.0 && state.slots.len() == slots)
            .unwrap_or_else(|| ServiceHostState {
                queue: queue.0,
                dispatch_due: self.frame,
                release_due: 0,
                slots: vec![
                    ServiceSlotState {
                        in_flight: None,
                        rebuild_due: self.rules.queue_managers[queue.0 as usize]
                            .service
                            .and_then(|s| s.vacancy_delay)
                            .map(|_| self.frame)
                    };
                    slots
                ],
            })
    }

    pub(crate) fn settle_service_releases(&mut self) {
        let pending = std::mem::take(&mut self.entities.service_releases);
        for (host, index) in pending {
            if !self.is_alive_slot(host) {
                continue;
            }
            let Some((queue, rule)) = self.controlled_service(host) else {
                continue;
            };
            let Some(delay) = rule.vacancy_delay else {
                continue;
            };
            if self.service_slot_occupied(host, queue, index) {
                continue;
            }
            let mut state = self.take_service_state(host, queue);
            let i = usize::from(index);
            if i < state.slots.len() && state.slots[i].rebuild_due.is_none() {
                state.slots[i].rebuild_due = Some(self.frame.saturating_add(delay));
            }
            self.entities.service_hosts.insert(host.slot, state);
            self.index_vacancy_deadline(host);
        }
    }

    pub(crate) fn invalidate_service_clients(&mut self, host: SlotHandle) {
        let clients = self
            .entities
            .service_clients
            .get(host.slot)
            .cloned()
            .unwrap_or_default();
        for client in clients {
            if !self.is_alive_slot(client) {
                continue;
            }
            let Some(lease) = self
                .entities
                .vector_bodies
                .get(client.slot)
                .and_then(|b| b.service)
                .filter(|lease| lease.host == host)
            else {
                continue;
            };
            if self.rules.queue_managers[lease.queue.0 as usize]
                .service
                .is_some_and(|s| s.dependent)
                || lease.phase == ServicePhase::Parked
            {
                // Only independent airborne clients can divert.
                self.destroy_entity_with_refund::<false>(client, false);
                continue;
            }
            // Fixed airfields keep the existing divert-to-another-pad strategy,
            // applied immediately so no stale lease survives the owner change.
            let Some(mut next) = self.alternative_service(client, lease) else {
                self.destroy_entity_with_refund::<false>(client, false);
                continue;
            };
            next.phase = ServicePhase::Returning;
            self.clear_force_attack(client);
            self.cancel_weapon_operations(client);
            self.entities.bind_service(client, next);
        }
        self.settle_service_releases();
    }

    /// Applies the explicit service target filter without a range search.
    /// A filter is only meaningful for entity targets; no fabricated range
    /// or global search substitutes for an absent or mismatched target.
    pub(crate) fn service_target_valid(
        &self,
        host: SlotHandle,
        target: ForceTarget,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let Some((_, rule)) = self.controlled_service(host) else {
            return Ok(true);
        };
        let Some(filter_id) = rule.target_filter else {
            return Ok(true);
        };
        let (ForceTarget::Entity(entity) | ForceTarget::HostileEntity(entity)) = target else {
            return Ok(false);
        };
        let Some(filter) = self.rules.filters.get(filter_id.0 as usize) else {
            return Ok(false);
        };
        let Some(owner) = self.owner_slot(host) else {
            return Ok(false);
        };
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(host),
            source: Some(host),
            caster_house: Some(owner),
            target: Some(entity),
            target_cell: None,
            target_surface: None,
            depth: 0,
            sequence_parent: None,
        };
        self.target_filter(Some(filter), event, host, entity, None, budget)
    }

    fn service_host_target(
        &self,
        host: SlotHandle,
        budget: &mut usize,
    ) -> Result<Option<ForceTarget>, ()> {
        let Some(target) = self.force_attack_target(host) else {
            return Ok(None);
        };
        if self.ordered_attack_target_valid(host, target, budget)?
            && self.service_target_valid(host, target, budget)?
        {
            Ok(Some(target))
        } else {
            Ok(None)
        }
    }

    fn parked_service_client(
        &self,
        host: SlotHandle,
        queue: QueueManagerId,
        rule: ServiceDef,
    ) -> Option<(SlotHandle, ServiceLease)> {
        let mut candidate: Option<(u16, SlotHandle, ServiceLease)> = None;
        for &client in self
            .entities
            .service_clients
            .get(host.slot)
            .into_iter()
            .flatten()
        {
            if !self.is_alive_slot(client) || self.owner_slot(client) != self.owner_slot(host) {
                continue;
            }
            let Some(lease) = self
                .entities
                .vector_bodies
                .get(client.slot)
                .and_then(|b| b.service)
            else {
                continue;
            };
            if lease.host != host || lease.queue != queue || lease.phase != ServicePhase::Parked {
                continue;
            }
            if lease.due != 0 {
                continue;
            }
            let counter = &self.rules.counters()[rule.resource.0 as usize];
            let level = self
                .counter_slot(SlotTarget::Entity(client), rule.resource)
                .unwrap_or(counter.min);
            if level <= counter.min {
                continue;
            }
            if candidate
                .is_none_or(|(index, slot, _)| (lease.index, client.slot) < (index, slot.slot))
            {
                candidate = Some((lease.index, client, lease));
            }
        }
        candidate.map(|(_, client, lease)| (client, lease))
    }

    fn assign_service_order(&mut self, client: SlotHandle, target: ForceTarget) {
        if self.force_attack_target(client) == Some(target) {
            return;
        }
        self.cancel_weapon_operations(client);
        self.entities.force_attack.insert(client.slot, target);
        self.force_movement_start(client);
    }

    pub(super) fn process_service_host(&mut self, host: SlotHandle) {
        let Some((queue, rule)) = self.controlled_service(host) else {
            return;
        };
        if rule.dispatch == 0 {
            return;
        }
        let mut state = self.take_service_state(host, queue);
        if self.frame < state.dispatch_due {
            self.entities.service_hosts.insert(host.slot, state);
            return;
        }
        let mut budget = self.area_work_remaining;
        let checked = self.service_host_target(host, &mut budget);
        self.area_work_remaining = budget;
        let order = match checked {
            Ok(order) => order,
            Err(()) => {
                self.entities.service_hosts.insert(host.slot, state);
                return;
            }
        };
        state.dispatch_due = self.frame.saturating_add(rule.dispatch);
        if let Some(target) = order {
            if self.frame >= state.release_due
                && let Some((client, mut lease)) = self.parked_service_client(host, queue, rule)
                && let Some(pose) = self.service_pose(lease)
            {
                self.update_parked_pose(client, pose);
                lease.phase = ServicePhase::Departing;
                lease.due = 0;
                let facing = self.service_facing(lease);
                if let Some(body) = self.entities.vector_bodies.get_mut(client.slot) {
                    body.ground_facing = facing;
                }
                self.entities.bind_service(client, lease);
                self.sync_service_presence(client, ServicePhase::Parked, ServicePhase::Departing);
                state.release_due = self.frame.saturating_add(rule.release);
            }
            let clients = self
                .entities
                .service_clients
                .get(host.slot)
                .cloned()
                .unwrap_or_default();
            for client in clients {
                if !self.is_alive_slot(client) || self.owner_slot(client) != self.owner_slot(host) {
                    continue;
                }
                let Some(phase) = self
                    .entities
                    .vector_bodies
                    .get(client.slot)
                    .and_then(|b| b.service)
                    .map(|s| s.phase)
                else {
                    continue;
                };
                if !matches!(phase, ServicePhase::Active | ServicePhase::Departing) {
                    continue;
                }
                self.assign_service_order(client, target);
            }
        } else {
            let clients = self
                .entities
                .service_clients
                .get(host.slot)
                .cloned()
                .unwrap_or_default();
            for client in clients {
                if self.is_alive_slot(client) {
                    self.clear_force_attack(client);
                }
            }
        }
        self.entities.service_hosts.insert(host.slot, state);
    }
}
