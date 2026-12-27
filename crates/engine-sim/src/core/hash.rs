// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// FNV-1a over explicit little-endian fields in canonical slot/ID order.
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv(0xcbf29ce484222325);
        h.bytes(b"VERA-SIM-STATE");
        h.u64(self.rules_fingerprint);
        match self.map_fingerprint {
            Some(fingerprint) => {
                h.u8(1);
                h.u64(fingerprint);
            }
            None => h.u8(0),
        }
        h.u64(self.frame);
        // Optional credit precedes the mandatory halted bit (0/1).
        if self.vector_body_credit > 0 {
            h.u8(2);
            h.u32(self.vector_body_credit);
        }
        h.u8(self.halted as u8);
        h.u64(self.entities.generations.len() as u64);
        for (i, &generation) in self.entities.generations.iter().enumerate() {
            h.u32(generation);
            h.u8(self.entities.live[i] as u8);
            if self.entities.live[i] {
                h.u32(self.entities.owners[i].0);
                if let Some(binding) = self.entities.ownership.get(i as u32) {
                    use crate::world::owner::Ownership;
                    match *binding {
                        Ownership::Lease {
                            source,
                            original,
                            since,
                        } => {
                            h.u8(2);
                            h.u32(source.slot);
                            h.u32(source.generation);
                            h.u32(original.0);
                            h.u64(since);
                        }
                        Ownership::Permanent => h.u8(3),
                    }
                }
                let recorded = self.entities.recorded_owner.get(i as u32);
                let appearance = self.entities.appearances.get(i as u32);
                h.u8(u8::from(recorded.is_some()) | (u8::from(appearance.is_some()) << 1));
                if let Some(owner) = recorded {
                    h.u32(owner.0);
                }
                if let Some(face) = appearance {
                    h.u32(face.template.0);
                    h.u32(face.owner.map_or(u32::MAX, |owner| owner.0));
                }
                h.u32(self.entities.templates[i].0);
                if let Some(&hp) = self.entities.health.get(i as u32) {
                    h.i64(hp);
                }
                if let Some(body) = self.entities.vector_bodies.get(i as u32) {
                    h.u8(1);
                    body.hash(&mut h);
                } else {
                    h.u8(0);
                }
                if let Some(events) = self.entities.vector_events.get(i as u32) {
                    h.u8(1);
                    events.hash(&mut h);
                } else {
                    h.u8(0);
                }
                let host = self.entities.service_hosts.get(i as u32);
                let visit = self.entities.surface_visits.get(i as u32);
                h.u8(u8::from(host.is_some()) | (u8::from(visit.is_some()) << 1));
                if let Some(host) = host {
                    h.u32(host.queue);
                    h.u64(host.dispatch_due);
                    h.u64(host.release_due);
                    h.u64(host.slots.len() as u64);
                    for slot in &host.slots {
                        match slot.rebuild_due {
                            Some(due) => {
                                h.u8(1);
                                h.u64(due);
                            }
                            None => h.u8(0),
                        }
                    }
                }
                if let Some(visit) = visit {
                    visit.hash(&mut h);
                }
                h.i64(self.entities.positions[i].x.to_bits());
                h.i64(self.entities.positions[i].y.to_bits());
                h.i64(self.entities.heights[i].to_bits());
                h.u8(self.entities.layers[i] as u8);
                h.bytes(&self.entities.surfaces[i].to_le_bytes());
                let components = &self.entities.entity_components[i];
                h.u64(components.tags.len() as u64);
                for &id in &components.tags {
                    h.u32(id);
                }
                h.u64(components.counters.len() as u64);
                for &id in &components.counters {
                    h.u32(id);
                    h.i64(
                        *self.entities.entity_counters[id as usize]
                            .as_ref()
                            .unwrap()
                            .get(i as u32)
                            .unwrap(),
                    );
                }
                self.entities.modifiers.hash_slot(i as u32, &mut h);
                self.entities.data_links.hash_slot(i as u32, &mut h);
                self.entities.statuses.hash_slot(i as u32, &mut h);
                self.hash_topology_slot(i as u32, &mut h);
                // Presence follows the hashed immutable template. The per-frame
                // turn latch cannot affect a later frame.
                self.entities.network.hash_receiver(i as u32, &mut h);
                if let Some(axis) = self.entities.aim_axes.get(i as u32) {
                    axis.hash(&mut h);
                }
                // The following mandatory rally tag (0/1) terminates the optional records.
                if let Some(ride) = self.entities.rides.get(i as u32) {
                    h.u8(2);
                    h.i64(ride.height);
                    h.i64(ride.velocity);
                }
                if let Some(until) = self.entities.recovery.get(i as u32) {
                    h.u8(3);
                    h.u64(*until);
                }
                if let Some(cell) = self.entities.rally_points.get(i as u32) {
                    h.u8(1);
                    h.u32(cell.x as u32);
                    h.u32(cell.y as u32);
                } else {
                    h.u8(0);
                }
            }
        }
        h.u64(self.entities.free.len() as u64);
        for &slot in &self.entities.free {
            h.u32(slot);
        }
        h.u64(self.houses.len() as u64);
        for ((house, setup), outcome) in self
            .houses
            .iter()
            .zip(&self.house_setup)
            .zip(&self.house_outcomes)
        {
            h.u32(setup.side);
            h.u32(setup.alliance);
            h.u8(*outcome as u8);
            h.u64(house.tags.len() as u64);
            for id in house.tags.iter() {
                h.u32(id as u32);
            }
            h.u64(house.changed_counters.len() as u64);
            for &id in &house.changed_counters {
                h.u32(id);
                h.i64(house.counters[self.house_counter_index[id as usize].unwrap()]);
            }
        }
        h.u64(self.alliances.len() as u64);
        for (id, group) in &self.alliances {
            h.u32(*id);
            hash_group(&mut h, group);
        }
        h.u64(self.sides.len() as u64);
        for (id, group) in &self.sides {
            h.u32(*id);
            hash_group(&mut h, group);
        }
        hash_group(&mut h, &self.global);
        self.surface_passability.hash(&mut h);
        self.movement.hash(&mut h, self.threat_sources_fingerprint);
        self.registry.hash(&mut h);
        self.timers.hash(&mut h);
        if let Some(watches) = &self.watches {
            watches.hash(&mut h);
        }
        self.cooldowns.hash(&mut h);
        self.entities.statuses.hash(&mut h);
        self.damage.hash(&mut h);
        self.weapons.hash(&mut h, &self.entities.generations);
        self.entities.network.hash(&mut h);
        self.hash_force_attacks(&mut h);
        self.fields.hash(&mut h);
        self.tile_effects.hash(&mut h);
        self.tile_resources.hash(&mut h);
        self.gather.hash(&mut h);
        self.production.hash(&mut h);
        self.house_tags.hash_pending(&mut h);
        self.entities.data_links.hash_pending(&mut h);
        self.auto_production.hash(&mut h);
        self.abilities.hash(&mut h);
        self.operation_store.hash(&mut h, &self.rules.abilities);
        if let Some(fog) = &self.fog {
            h.u8(1);
            fog.hash(&mut h);
        } else {
            h.u8(0);
        }
        h.u64(self.pending_operation_funds.len() as u64);
        for handle in &self.pending_operation_funds {
            h.u32(handle.slot);
            h.u32(handle.generation);
        }
        h.0
    }
}
fn hash_group(h: &mut Fnv, group: &Group) {
    h.u64(group.tags.len() as u64);
    for tag in group.tags.iter() {
        h.u32(tag as u32);
    }
    h.u64(group.counters.len() as u64);
    for (id, value) in &group.counters {
        h.u32(id.0);
        h.i64(*value);
    }
}
pub(crate) struct Fnv(u64);
impl Fnv {
    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x100000001b3);
        }
    }
    pub(crate) fn u8(&mut self, n: u8) {
        self.bytes(&[n]);
    }
    pub(crate) fn u16(&mut self, n: u16) {
        self.bytes(&n.to_le_bytes());
    }
    pub(crate) fn u32(&mut self, n: u32) {
        self.bytes(&n.to_le_bytes());
    }
    pub(crate) fn u64(&mut self, n: u64) {
        self.bytes(&n.to_le_bytes());
    }
    pub(crate) fn i64(&mut self, n: i64) {
        self.bytes(&n.to_le_bytes());
    }
}
