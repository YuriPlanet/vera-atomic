// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A queue slot can outlive its order while the produced child still exists.
//! Live occupancy is a derived index. Only unexpired delays need hashing.
use super::*;
use crate::slot_deadline::{EntityDeadline, SlotDeadlineHeap};
use engine_schema::QueueManagerId;

#[derive(Default)]
struct Reservations {
    // Sorted by queue id, counts include the cooldown period.
    counts: Vec<(QueueManagerId, u16)>,
    cooling: Vec<(u64, DataLinkId)>,
}

impl Reservations {
    fn reserve(&mut self, queue: QueueManagerId) {
        match self.counts.binary_search_by_key(&queue, |e| e.0) {
            Ok(i) => self.counts[i].1 += 1,
            Err(i) => self.counts.insert(i, (queue, 1)),
        }
    }

    fn release(&mut self, queue: QueueManagerId) {
        let i = self
            .counts
            .binary_search_by_key(&queue, |e| e.0)
            .expect("retained place");
        self.counts[i].1 -= 1;
        if self.counts[i].1 == 0 {
            self.counts.remove(i);
        }
    }
}

#[derive(Default)]
pub(super) struct Retention {
    slots: DenseSparseSet<Reservations>,
    due: SlotDeadlineHeap<EntityDeadline>,
}

impl Retention {
    fn entry(&mut self, source: SlotHandle) -> &mut Reservations {
        if self.slots.get(source.slot).is_none() {
            self.slots.insert(source.slot, Reservations::default());
        }
        self.slots.get_mut(source.slot).unwrap()
    }

    fn delay(&mut self, source: SlotHandle, link: DataLinkId, due: u64) {
        let cooling = &mut self.entry(source).cooling;
        let index = cooling.partition_point(|&entry| entry <= (due, link));
        cooling.insert(index, (due, link));
        if index == 0 {
            self.due.set(EntityDeadline { owner: source, due });
        }
    }

    pub(super) fn retire(&mut self, owner: SlotHandle) {
        self.due.remove(owner);
        self.slots.remove(owner.slot);
    }

    pub(super) fn hash(&self, slot: u32, h: &mut hash::Fnv) {
        if let Some(entry) = self.slots.get(slot)
            && !entry.cooling.is_empty()
        {
            h.u8(0xc1);
            h.u64(entry.cooling.len() as u64);
            for &(due, id) in &entry.cooling {
                h.u64(due);
                h.u32(id.0);
            }
        }
    }
}

impl Sim {
    pub(crate) fn retained_places(&self, source: SlotHandle, queue: QueueManagerId) -> usize {
        let Some(entry) = self.entities.data_links.retention.slots.get(source.slot) else {
            return 0;
        };
        entry
            .counts
            .binary_search_by_key(&queue, |e| e.0)
            .map_or(0, |i| usize::from(entry.counts[i].1))
    }

    pub(super) fn retain_child_place(&mut self, source: SlotHandle, id: DataLinkId) {
        let Some(queue) = self.rules.data_links[id.0 as usize].retain_queue else {
            return;
        };
        self.entities
            .data_links
            .retention
            .entry(source)
            .reserve(queue);
        self.auto_production.wake_local(source);
    }

    pub(super) fn release_child_place(&mut self, link: Link) {
        let def = &self.rules.data_links[link.id.0 as usize];
        let Some(queue) = def.retain_queue else {
            return;
        };
        if link.reverse_index.is_none() {
            return;
        }
        let source = link.source;
        let store = &mut self.entities.data_links.retention;
        if def.reuse_delay > 0 {
            store.delay(
                source,
                link.id,
                self.frame.saturating_add(u64::from(def.reuse_delay)),
            );
        } else {
            store.entry(source).release(queue);
            self.auto_production.wake_local(source);
        }
    }

    pub(crate) fn expire_retained_places(&mut self) {
        let store = &mut self.entities.data_links.retention;
        while let Some(EntityDeadline { owner, .. }) = store.due.pop_due(self.frame) {
            let entry = store.slots.get_mut(owner.slot).expect("scheduled source");
            let ready = entry.cooling.partition_point(|e| e.0 <= self.frame);
            for i in 0..ready {
                let id = entry.cooling[i].1;
                entry.release(self.rules.data_links[id.0 as usize].retain_queue.unwrap());
            }
            entry.cooling.drain(..ready);
            if let Some(&(due, _)) = entry.cooling.first() {
                store.due.set(EntityDeadline { owner, due });
            }
            self.auto_production.wake_local(owner);
        }
    }

    pub(super) fn take_following_delays(&mut self, source: SlotHandle) -> Vec<(u64, DataLinkId)> {
        let Some(entry) = self
            .entities
            .data_links
            .retention
            .slots
            .get_mut(source.slot)
        else {
            return Vec::new();
        };
        let mut pending = std::mem::take(&mut entry.cooling);
        pending.retain(|&(_, id)| {
            self.rules.data_links[id.0 as usize].on_source_lost == Some(SourceLost::FollowTransform)
        });
        pending
    }

    pub(super) fn restore_following_delays(
        &mut self,
        source: SlotHandle,
        pending: Vec<(u64, DataLinkId)>,
    ) {
        for (due, id) in pending {
            self.retain_child_place(source, id);
            self.entities.data_links.retention.delay(source, id, due);
        }
    }
}
