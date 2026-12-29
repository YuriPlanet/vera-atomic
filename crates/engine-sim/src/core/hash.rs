// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// FNV-1a over explicit little-endian fields in canonical slot/ID order.
    pub fn state_hash(&self) -> u64 {
        let mut h = self.state_hash_prefix();
        self.state_hash_suffix(&mut h);
        h.0
    }

    /// Prepare the identical canonical stream for an external recorder.
    /// No references to the live simulation survive this call.
    pub fn prepare_state_hash(&self, work: &mut StateHashWork) {
        work.prefix = self.state_hash_prefix().0;
        work.reset();
        self.state_hash_suffix(work);
    }

    fn state_hash_prefix(&self) -> Fnv {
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
        h
    }

    fn state_hash_suffix(&self, h: &mut impl HashSink) {
        if let Some(fog) = &self.fog {
            fog.hash(h);
        } else {
            h.u8(0);
        }
        h.u64(self.pending_operation_funds.len() as u64);
        for handle in &self.pending_operation_funds {
            h.u32(handle.slot);
            h.u32(handle.generation);
        }
    }
}

/// Reusable, immutable between preparation and evaluation. In particular
/// the map-sized visibility arrays do not require a second live world.
#[derive(Default)]
pub struct StateHashWork {
    prefix: u64,
    bytes: Vec<u8>,
    used: usize,
    // Offsets refer to the packed byte stream. The worker restores the
    // contribution of omitted zero pages in their exact original order.
    zero_runs: Vec<(usize, u32)>,
}

impl StateHashWork {
    pub fn finish(&self) -> u64 {
        let mut h = Fnv(self.prefix);
        let mut start = 0;
        for &(end, len) in &self.zero_runs {
            h.blocks(&self.bytes[start..end]);
            h.0 = h.0.wrapping_mul(FNV_PRIME.wrapping_pow(len));
            start = end;
        }
        h.blocks(&self.bytes[start..self.used]);
        h.0
    }
}

pub(crate) trait HashSink {
    fn write(&mut self, bytes: &[u8]);
    fn u8(&mut self, n: u8) {
        self.write(&[n]);
    }
    fn u16(&mut self, n: u16) {
        self.write(&n.to_le_bytes());
    }
    fn u32(&mut self, n: u32) {
        self.write(&n.to_le_bytes());
    }
    fn u64(&mut self, n: u64) {
        self.write(&n.to_le_bytes());
    }
    fn masks(&mut self, values: &[u32]) {
        for &v in values {
            self.u32(v);
        }
    }
    fn counts(&mut self, values: &[u16]) {
        for &v in values {
            self.u16(v);
        }
    }
}

impl HashSink for Fnv {
    fn write(&mut self, bytes: &[u8]) {
        self.bytes(bytes);
    }
}

impl StateHashWork {
    fn reset(&mut self) {
        self.used = 0;
        self.zero_runs.clear();
    }

    // Reuse initialized storage. The previous frame can have a longer tail.
    fn allocate(&mut self, len: usize) -> &mut [u8] {
        let start = self.used;
        self.used += len;
        if self.used > self.bytes.len() {
            self.bytes.resize(self.used, 0);
        }
        &mut self.bytes[start..self.used]
    }

    #[inline]
    fn append_words<T: Copy + Eq + Default, const N: usize>(
        &mut self,
        values: &[T],
        encode: impl Fn(T) -> [u8; N] + Copy,
    ) {
        const PAGE: usize = 128;
        let mut first = 0;
        let (pages, _) = values.as_chunks::<PAGE>();
        for (i, page) in pages.iter().enumerate() {
            if *page != [T::default(); PAGE] {
                continue;
            }
            let offset = i * PAGE;
            if first != offset {
                self.copy_words(&values[first..offset], encode);
            }
            let bytes = (PAGE * N) as u32;
            if let Some((end, len)) = self.zero_runs.last_mut()
                && *end == self.used
                && let Some(total) = len.checked_add(bytes)
            {
                *len = total;
            } else {
                self.zero_runs.push((self.used, bytes));
            }
            first = offset + PAGE;
        }
        self.copy_words(&values[first..], encode);
    }

    #[inline]
    fn copy_words<T: Copy, const N: usize>(&mut self, values: &[T], encode: impl Fn(T) -> [u8; N]) {
        let buffer = self.allocate(values.len() * N);
        for (word, &value) in buffer.as_chunks_mut::<N>().0.iter_mut().zip(values) {
            *word = encode(value);
        }
    }
}

impl HashSink for StateHashWork {
    fn write(&mut self, bytes: &[u8]) {
        self.allocate(bytes.len()).copy_from_slice(bytes);
    }
    fn masks(&mut self, values: &[u32]) {
        self.append_words(values, u32::to_le_bytes);
    }
    fn counts(&mut self, values: &[u16]) {
        self.append_words(values, u16::to_le_bytes);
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
const FNV_PRIME: u64 = 0x100000001b3;
pub(crate) struct Fnv(u64);
impl Fnv {
    /// Empty coverage pages consist mostly of zero words. For an all-zero
    /// block the canonical byte update is exactly repeated multiplication.
    fn blocks(&mut self, bytes: &[u8]) {
        const WIDTH: usize = 32;
        let (blocks, tail) = bytes.as_chunks::<WIDTH>();
        for block in blocks {
            if *block == [0; WIDTH] {
                self.0 = self.0.wrapping_mul(FNV_PRIME.wrapping_pow(WIDTH as u32));
            } else {
                self.bytes(block);
            }
        }
        self.bytes(tail);
    }

    #[inline]
    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
    }
    #[inline]
    pub(crate) fn u8(&mut self, n: u8) {
        self.bytes(&[n]);
    }
    #[inline]
    pub(crate) fn u16(&mut self, n: u16) {
        self.bytes(&n.to_le_bytes());
    }
    #[inline]
    pub(crate) fn u32(&mut self, n: u32) {
        self.bytes(&n.to_le_bytes());
    }
    #[inline]
    pub(crate) fn u64(&mut self, n: u64) {
        self.bytes(&n.to_le_bytes());
    }
    #[inline]
    pub(crate) fn i64(&mut self, n: i64) {
        self.bytes(&n.to_le_bytes());
    }
}

#[cfg(test)]
mod block_tests {
    use super::*;

    #[test]
    fn reused_work_preserves_mixed_pages_and_discards_longer_tails() {
        let mut work = StateHashWork::default();
        for size in [1027, 128, 257, 0, 127, 512] {
            let mut counts = vec![0u16; size];
            let mut masks = vec![0u32; size];
            for i in (127..size).step_by(389) {
                counts[i] = 0x1234;
                masks[size - 1 - i] = 0x12345678;
            }
            work.reset();
            work.prefix = 0xcbf29ce484222325;
            let mut scalar = Fnv(work.prefix);
            fn feed(sink: &mut impl HashSink, counts: &[u16], masks: &[u32]) {
                sink.u8(5);
                sink.counts(counts);
                sink.masks(masks);
                sink.u64(71);
                sink.masks(&[0; 256]);
            }
            feed(&mut work, &counts, &masks);
            feed(&mut scalar, &counts, &masks);
            assert_eq!(work.finish(), scalar.0);
        }
    }

    #[test]
    fn sparse_and_dense_blocks_have_the_exact_scalar_digest() {
        let mut bytes = [0u8; 133];
        for stride in [1, 2, 7, 32, 33, 63, 96, 133] {
            bytes.fill(0);
            for (i, v) in bytes.iter_mut().enumerate().step_by(stride) {
                *v = (i + 1) as u8;
            }
            for n in 0..=bytes.len() {
                let mut scalar = Fnv(0xcbf29ce484222325);
                let mut batched = Fnv(scalar.0);
                scalar.bytes(&bytes[..n]);
                batched.blocks(&bytes[..n]);
                assert_eq!(scalar.0, batched.0);
            }
        }
    }
}
