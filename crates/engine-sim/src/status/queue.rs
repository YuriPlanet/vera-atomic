// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Indexed status deadlines without general event timer payloads or counters.
use super::{
    EventId, SlotHandle,
    hash::Fnv,
    storage::{DenseSparseSet, ScopedTags},
    timers::{TimerKind, TimerOccurrence, TimerTarget},
};

const DISARMED: usize = usize::MAX;
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Node {
    due: u64,
    target: TimerTarget,
    kind: TimerKind,
}
#[derive(Clone, Copy)]
struct Entry {
    generation: u32,
    kind: TimerKind,
    heap_index: usize,
}
#[derive(Default)]
struct Entries {
    by_key: Vec<Entry>,
    active: usize,
}

#[derive(Default)]
pub(super) struct Queue {
    entities: DenseSparseSet<Entries>,
    active_slots: ScopedTags,
    heap: Vec<Node>,
    cancelled: Vec<TimerKind>,
}
impl Queue {
    pub(super) fn due(&self, target: TimerTarget, kind: TimerKind) -> Option<u64> {
        let index = self.find(target, kind).ok()?;
        let heap_index = self.entries(target)[index].heap_index;
        (heap_index != DISARMED).then(|| self.heap[heap_index].due)
    }
    fn key(target: TimerTarget, kind: TimerKind) -> (u32, TimerKind) {
        let TimerTarget::Entity(entity) = target else {
            unreachable!("entity statuses only")
        };
        (entity.generation, kind)
    }
    fn entries(&self, target: TimerTarget) -> &[Entry] {
        let TimerTarget::Entity(entity) = target else {
            unreachable!("entity statuses only")
        };
        self.entities
            .get(entity.slot)
            .map_or(&[], |entries| &entries.by_key)
    }
    fn entries_mut(&mut self, target: TimerTarget) -> &mut Entries {
        let TimerTarget::Entity(entity) = target else {
            unreachable!("entity statuses only")
        };
        self.entities
            .get_mut(entity.slot)
            .expect("status queue entry")
    }
    fn find(&self, target: TimerTarget, kind: TimerKind) -> Result<usize, usize> {
        self.entries(target)
            .binary_search_by_key(&Self::key(target, kind), |entry| {
                (entry.generation, entry.kind)
            })
    }
    fn update_index(&mut self, index: usize) {
        let node = self.heap[index];
        let entry = self
            .find(node.target, node.kind)
            .expect("heap entry exists");
        self.entries_mut(node.target).by_key[entry].heap_index = index;
    }
    fn swap(&mut self, a: usize, b: usize) {
        self.heap.swap(a, b);
        self.update_index(a);
        self.update_index(b);
    }
    fn sift_up(&mut self, mut index: usize) -> usize {
        while index > 0 {
            let parent = (index - 1) / 2;
            if self.heap[parent] <= self.heap[index] {
                break;
            }
            self.swap(parent, index);
            index = parent;
        }
        index
    }
    fn sift_down(&mut self, mut index: usize) {
        loop {
            let left = index * 2 + 1;
            if left >= self.heap.len() {
                break;
            }
            let right = left + 1;
            let child = if right < self.heap.len() && self.heap[right] < self.heap[left] {
                right
            } else {
                left
            };
            if self.heap[index] <= self.heap[child] {
                break;
            }
            self.swap(index, child);
            index = child;
        }
    }
    pub(super) fn set(&mut self, target: TimerTarget, kind: TimerKind, due: u64) {
        let entry_index = self.find(target, kind);
        if let Ok(index) = entry_index {
            let heap_index = self.entries(target)[index].heap_index;
            if heap_index != DISARMED {
                self.heap[heap_index].due = due;
                let heap_index = self.sift_up(heap_index);
                self.sift_down(heap_index);
                return;
            }
        }
        let TimerTarget::Entity(entity) = target else {
            unreachable!("entity statuses only")
        };
        if self.entities.get(entity.slot).is_none() {
            self.entities.insert(entity.slot, Entries::default());
            self.active_slots.set(entity.slot as usize, true);
        }
        let heap_index = self.heap.len();
        let entries = self.entries_mut(target);
        match entry_index {
            Ok(index) => entries.by_key[index].heap_index = heap_index,
            Err(index) => entries.by_key.insert(
                index,
                Entry {
                    generation: entity.generation,
                    kind,
                    heap_index,
                },
            ),
        }
        entries.active += 1;
        self.heap.push(Node { due, target, kind });
        self.sift_up(heap_index);
    }
    pub(super) fn cancel(&mut self, target: TimerTarget, kind: TimerKind) {
        let Ok(entry) = self.find(target, kind) else {
            return;
        };
        let index = self.entries(target)[entry].heap_index;
        if index == DISARMED {
            return;
        }
        self.heap.swap_remove(index);
        if index < self.heap.len() {
            self.update_index(index);
            let index = self.sift_up(index);
            self.sift_down(index);
        }
        let entries = self.entries_mut(target);
        entries.by_key[entry].heap_index = DISARMED;
        entries.active -= 1;
        if entries.by_key.len() > 2 * entries.active {
            entries.by_key.retain(|entry| entry.heap_index != DISARMED);
        }
        if entries.active == 0 {
            let TimerTarget::Entity(entity) = target else {
                unreachable!()
            };
            self.entities.remove(entity.slot);
            self.active_slots.set(entity.slot as usize, false);
        }
    }
    pub(super) fn remove_entity(&mut self, entity: SlotHandle) {
        let target = TimerTarget::Entity(entity);
        let mut cancelled = std::mem::take(&mut self.cancelled);
        cancelled.extend(
            self.entries(target)
                .iter()
                .filter(|entry| {
                    entry.generation == entity.generation && entry.heap_index != DISARMED
                })
                .map(|entry| entry.kind),
        );
        for kind in cancelled.drain(..) {
            self.cancel(target, kind);
        }
        self.cancelled = cancelled;
    }
    pub(super) fn peek_due(&self, frame: u64) -> Option<(u64, TimerTarget, TimerKind)> {
        self.heap
            .first()
            .filter(|node| node.due <= frame)
            .map(|node| (node.due, node.target, node.kind))
    }
    pub(super) fn pop_due(&mut self, frame: u64) -> Option<(u64, TimerTarget, TimerKind)> {
        let node = self.peek_due(frame)?;
        self.cancel(node.1, node.2);
        Some(node)
    }
    pub(super) fn due_count(&self, frame: u64) -> usize {
        self.heap.iter().filter(|node| node.due <= frame).count()
    }
    pub(super) fn take_due(&mut self, frame: u64, out: &mut Vec<TimerOccurrence>) {
        let start = out.len();
        while let Some((_, target, kind)) = self.pop_due(frame) {
            out.push(TimerOccurrence {
                target,
                kind,
                caster_house: None,
                source: None,
            });
        }
        out[start..].sort_by_key(|occurrence| (occurrence.target, occurrence.kind));
    }
    pub(super) fn hash(&self, h: &mut Fnv) {
        h.u64(self.heap.len() as u64);
        for slot in self.active_slots.iter() {
            for entry in &self
                .entities
                .get(slot as u32)
                .expect("active status timers")
                .by_key
            {
                if entry.heap_index == DISARMED {
                    continue;
                }
                let TimerKind::Signal(EventId(id)) = entry.kind else {
                    unreachable!("status signals only")
                };
                h.u8(1);
                h.u32(slot as u32);
                h.u32(entry.generation);
                h.u8(1);
                h.u32(id);
                h.u64(self.heap[entry.heap_index].due);
                h.u8(0);
                h.u8(0);
            }
        }
        h.u64(0);
        h.u64(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timers::Timers;

    #[test]
    fn indexed_deadlines_match_general_timers_through_resets_and_reuse() {
        let mut queue = Queue::default();
        let mut reference = Timers::default();
        let target = |slot, generation| TimerTarget::Entity(SlotHandle { slot, generation });
        for slot in 0..64 {
            let key = TimerKind::Signal(EventId(slot % 7));
            let due = u64::from(64 - slot);
            queue.set(target(slot, 1), key, due);
            reference.set(target(slot, 1), key, due);
        }
        for due in 1..1000 {
            let key = TimerKind::Signal(EventId(3));
            queue.set(target(3, 1), key, due);
            reference.set(target(3, 1), key, due);
        }
        assert_eq!(queue.heap.len(), 64);
        queue.remove_entity(SlotHandle {
            slot: 3,
            generation: 1,
        });
        reference.remove_entity(SlotHandle {
            slot: 3,
            generation: 1,
        });
        queue.set(target(3, 2), TimerKind::Signal(EventId(3)), 5);
        reference.set(target(3, 2), TimerKind::Signal(EventId(3)), 5);
        for frame in 0..=1000 {
            assert_eq!(queue.due_count(frame), reference.due_count(frame));
            while let Some(node) = reference.pop_due(frame) {
                assert_eq!(queue.pop_due(frame), Some(node));
            }
            assert_eq!(queue.peek_due(frame), None);
        }
        assert!(queue.heap.is_empty());
    }
}
