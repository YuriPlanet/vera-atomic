// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A host indexes its active guests in one place. The actual lease lives
//! on the guest. Airborne products keep their queue slot on excursions;
//! surface visits are tied to the operation that claimed a walkable bay.
use super::*;
use crate::operation_store::OperationHandle;
use engine_schema::{AbilityId, QueueManagerId};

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
pub(crate) struct ServiceLease<K = QueueManagerId> {
    pub host: SlotHandle,
    pub assignment: K,
    pub index: u16,
    pub phase: ServicePhase,
    pub due: u64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Visit {
    pub pending: Option<OperationHandle>,
    pub ability: AbilityId,
}

pub(crate) type SurfaceVisit = ServiceLease<Visit>;

impl SurfaceVisit {
    pub(crate) fn hash(&self, h: &mut crate::hash::Fnv) {
        h.u32(self.host.slot);
        h.u32(self.host.generation);
        h.u32(self.assignment.ability.0);
        if let Some(op) = self.assignment.pending {
            h.u8(1);
            h.u32(op.slot);
            h.u32(op.generation);
        } else {
            h.u8(0);
        }
        h.u32(u32::from(self.index));
        h.u8(self.phase as u8);
        h.u64(self.due);
    }
}

impl crate::storage::EntityStore {
    pub(crate) fn unlink_service(&mut self, entity: SlotHandle, host: SlotHandle) {
        if let Some(clients) = self.service_clients.get_mut(host.slot) {
            clients.retain(|&client| client != entity);
            if clients.is_empty() {
                self.service_clients.remove(host.slot);
            }
        }
    }

    pub(crate) fn link_service(&mut self, entity: SlotHandle, host: SlotHandle) {
        if let Some(clients) = self.service_clients.get_mut(host.slot) {
            clients.push(entity);
        } else {
            self.service_clients.insert(host.slot, vec![entity]);
        }
    }

    pub(crate) fn retire_visit(&mut self, guest: SlotHandle) {
        if let Some(lease) = self.surface_visits.remove(guest.slot) {
            self.unlink_service(guest, lease.host);
        }
    }

    // Slots are bounded to 256 in both compiler entry points. Ground bays
    // and each production manager occupy separate sets on the same host.
    pub(crate) fn occupied_slots(
        &self,
        host: SlotHandle,
        queue: Option<QueueManagerId>,
    ) -> [bool; 256] {
        let mut taken = [false; 256];
        for &client in self.service_clients.get(host.slot).into_iter().flatten() {
            let index = match queue {
                Some(queue) => self
                    .vector_bodies
                    .get(client.slot)
                    .and_then(|b| b.service_lease())
                    .filter(|s| s.host == host && s.assignment == queue)
                    .map(|s| s.index),
                None => self
                    .surface_visits
                    .get(client.slot)
                    .filter(|s| s.host == host)
                    .map(|s| s.index),
            };
            if let Some(i) = index {
                taken[usize::from(i)] = true;
            }
        }
        taken
    }
}
