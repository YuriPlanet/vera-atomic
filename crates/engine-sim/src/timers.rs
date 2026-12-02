// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Due-frame scheduler with one indexed heap node per active timer.

use super::{
    EventId, HouseId, SlotHandle,
    hash::Fnv,
    storage::{DenseSparseSet, ScopedTags},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum TimerTarget {
    Global,
    Entity(SlotHandle),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum TimerKind {
    Periodic(u64),
    Signal(EventId),
    AbilityCooldown(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TimerOccurrence {
    pub(super) target: TimerTarget,
    pub(super) kind: TimerKind,
    pub(super) caster_house: Option<HouseId>,
    pub(super) source: Option<SlotHandle>,
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    generation: u32,
    kind: TimerKind,
    heap_index: usize,
    caster_house: Option<HouseId>,
    source: Option<SlotHandle>,
}

const DISARMED: usize = usize::MAX;

#[derive(Default)]
struct Entries {
    by_key: Vec<Entry>,
    active: usize,
}

impl Entries {
    fn disarm(&mut self, index: usize) {
        self.by_key[index].heap_index = DISARMED;
        self.active -= 1;
        // Compact in bulk. Removing each entry would shift the remaining due
        // timers once per deadline when many signals share a target.
        if self.by_key.len() > 2 * self.active {
            self.by_key.retain(|entry| entry.heap_index != DISARMED);
        }
    }

    fn active(&self) -> impl Iterator<Item = &Entry> {
        self.by_key
            .iter()
            .filter(|entry| entry.heap_index != DISARMED)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Node {
    due: u64,
    target: TimerTarget,
    kind: TimerKind,
}

/// Entries are sorted within each directly indexed target slot; the heap holds
/// exactly one node per entry, so repeated resets never accumulate stale nodes.
#[derive(Default)]
pub(super) struct Timers {
    global: Entries,
    entities: DenseSparseSet<Entries>,
    active_slots: ScopedTags,
    heap: Vec<Node>,
    cancelled: Vec<TimerKind>,
    global_counts: Vec<(EventId, u64)>,
    entity_counts: DenseSparseSet<(u32, Vec<(EventId, u64)>)>,
    count_slots: ScopedTags,
}

impl Timers {
    pub(super) fn due(&self, target: TimerTarget, kind: TimerKind) -> Option<u64> {
        let index = self.find(target, kind).ok()?;
        let heap_index = self.entries(target)[index].heap_index;
        (heap_index != DISARMED).then(|| self.heap[heap_index].due)
    }

    pub(super) fn cancel(&mut self, target: TimerTarget, kind: TimerKind) {
        self.remove(target, kind);
    }

    pub(super) fn triggered(&self, target: TimerTarget, id: EventId) -> u64 {
        let counts = match target {
            TimerTarget::Global => Some(&self.global_counts),
            TimerTarget::Entity(entity) => self
                .entity_counts
                .get(entity.slot)
                .filter(|entry| entry.0 == entity.generation)
                .map(|entry| &entry.1),
        };
        counts
            .and_then(|counts| {
                counts
                    .binary_search_by_key(&id, |entry| entry.0)
                    .ok()
                    .map(|i| counts[i].1)
            })
            .unwrap_or(0)
    }

    pub(super) fn record_dispatch(&mut self, target: TimerTarget, id: EventId) {
        let counts = match target {
            TimerTarget::Global => &mut self.global_counts,
            TimerTarget::Entity(entity) => {
                if self.entity_counts.get(entity.slot).is_none() {
                    self.entity_counts
                        .insert(entity.slot, (entity.generation, Vec::new()));
                    self.count_slots.set(entity.slot as usize, true);
                }
                let entry = self
                    .entity_counts
                    .get_mut(entity.slot)
                    .expect("count entry");
                if entry.0 != entity.generation {
                    *entry = (entity.generation, Vec::new());
                }
                &mut entry.1
            }
        };
        match counts.binary_search_by_key(&id, |entry| entry.0) {
            Ok(index) => counts[index].1 = counts[index].1.saturating_add(1),
            Err(index) => counts.insert(index, (id, 1)),
        }
    }
    fn key(target: TimerTarget, kind: TimerKind) -> (u32, TimerKind) {
        let generation = match target {
            TimerTarget::Global => 0,
            TimerTarget::Entity(handle) => handle.generation,
        };
        (generation, kind)
    }

    fn entries(&self, target: TimerTarget) -> &[Entry] {
        match target {
            TimerTarget::Global => &self.global.by_key,
            TimerTarget::Entity(handle) => self
                .entities
                .get(handle.slot)
                .map_or(&[], |entries| &entries.by_key),
        }
    }

    fn entries_mut(&mut self, target: TimerTarget) -> &mut Entries {
        match target {
            TimerTarget::Global => &mut self.global,
            TimerTarget::Entity(handle) => self
                .entities
                .get_mut(handle.slot)
                .expect("entries exist for this target"),
        }
    }

    fn find(&self, target: TimerTarget, kind: TimerKind) -> Result<usize, usize> {
        self.entries(target)
            .binary_search_by_key(&Self::key(target, kind), |e| (e.generation, e.kind))
    }

    fn update_index(&mut self, index: usize) {
        let node = self.heap[index];
        let entry = self
            .find(node.target, node.kind)
            .expect("heap entry exists");
        self.entries_mut(node.target).by_key[entry].heap_index = index;
    }

    fn swap_heap(&mut self, a: usize, b: usize) {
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
            self.swap_heap(parent, index);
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
            self.swap_heap(index, child);
            index = child;
        }
    }

    fn remove(&mut self, target: TimerTarget, kind: TimerKind) -> Option<Node> {
        let entry = self.find(target, kind).ok()?;
        let index = self.entries(target)[entry].heap_index;
        if index == DISARMED {
            return None;
        }
        let removed = self.heap.swap_remove(index);
        if index < self.heap.len() {
            self.update_index(index);
            let index = self.sift_up(index);
            self.sift_down(index);
        }
        let entries = self.entries_mut(target);
        entries.disarm(entry);
        if entries.active == 0
            && let TimerTarget::Entity(entity) = target
        {
            self.entities.remove(entity.slot);
            self.active_slots.set(entity.slot as usize, false);
        }
        Some(removed)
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
        if let TimerTarget::Entity(entity) = target
            && self.entities.get(entity.slot).is_none()
        {
            self.entities.insert(entity.slot, Entries::default());
            self.active_slots.set(entity.slot as usize, true);
        }
        let heap_index = self.heap.len();
        let entries = self.entries_mut(target);
        match entry_index {
            Ok(index) => {
                entries.by_key[index].heap_index = heap_index;
                entries.by_key[index].caster_house = None;
                entries.by_key[index].source = None;
            }
            Err(index) => entries.by_key.insert(
                index,
                Entry {
                    generation: Self::key(target, kind).0,
                    kind,
                    heap_index,
                    caster_house: None,
                    source: None,
                },
            ),
        }
        entries.active += 1;
        self.heap.push(Node { due, target, kind });
        self.sift_up(heap_index);
    }

    pub(super) fn set_with_caster(
        &mut self,
        target: TimerTarget,
        kind: TimerKind,
        due: u64,
        caster_house: Option<HouseId>,
        source: Option<SlotHandle>,
    ) {
        self.set(target, kind, due);
        let index = self.find(target, kind).expect("timer just set");
        self.entries_mut(target).by_key[index].caster_house = caster_house;
        self.entries_mut(target).by_key[index].source = source;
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
            self.remove(target, kind);
        }
        self.cancelled = cancelled;
        if self
            .entity_counts
            .get(entity.slot)
            .is_some_and(|entry| entry.0 == entity.generation)
        {
            self.entity_counts.remove(entity.slot);
            self.count_slots.set(entity.slot as usize, false);
        }
    }

    #[cfg(test)]
    fn peek_due(&self, frame: u64) -> Option<(u64, TimerTarget, TimerKind)> {
        self.heap
            .first()
            .filter(|node| node.due <= frame)
            .map(|node| (node.due, node.target, node.kind))
    }

    #[cfg(test)]
    pub(super) fn pop_due(&mut self, frame: u64) -> Option<(u64, TimerTarget, TimerKind)> {
        let node = self.peek_due(frame)?;
        self.remove(node.1, node.2);
        Some(node)
    }

    #[cfg(test)]
    pub(super) fn due_count(&self, frame: u64) -> usize {
        self.heap.iter().filter(|node| node.due <= frame).count()
    }

    pub(super) fn take_due(&mut self, frame: u64, out: &mut Vec<TimerOccurrence>) {
        let start = out.len();
        while let Some(node) = self.heap.first().copied().filter(|node| node.due <= frame) {
            // Cooldowns are queried by their owner, not dispatched as ECA events.
            if !matches!(node.kind, TimerKind::AbilityCooldown(_)) {
                out.push(TimerOccurrence {
                    target: node.target,
                    kind: node.kind,
                    caster_house: self.entries(node.target)
                        [self.find(node.target, node.kind).expect("active timer")]
                    .caster_house,
                    source: self.entries(node.target)
                        [self.find(node.target, node.kind).expect("active timer")]
                    .source,
                });
            }
            if let TimerKind::Periodic(interval) = node.kind
                && interval > 0
                && let Some(next) = node.due.checked_add(interval)
            {
                self.set(node.target, node.kind, next);
            } else {
                self.remove(node.target, node.kind);
            }
        }
        out[start..].sort_by_key(|occurrence| (occurrence.target, occurrence.kind));
    }

    pub(super) fn hash(&self, h: &mut Fnv) {
        h.u64(self.heap.len() as u64);
        for entry in self.global.active() {
            self.hash_entry(h, TimerTarget::Global, entry);
        }
        for slot in self.active_slots.iter() {
            let slot = slot as u32;
            for entry in self
                .entities
                .get(slot)
                .expect("indexed active timers")
                .active()
            {
                self.hash_entry(
                    h,
                    TimerTarget::Entity(SlotHandle {
                        slot,
                        generation: entry.generation,
                    }),
                    entry,
                );
            }
        }
        h.u64(self.global_counts.len() as u64);
        for &(id, count) in &self.global_counts {
            h.u32(id.0);
            h.u64(count);
        }
        h.u64(self.count_slots.len() as u64);
        for slot in self.count_slots.iter() {
            let (generation, counts) = self.entity_counts.get(slot as u32).expect("count slot");
            h.u32(slot as u32);
            h.u32(*generation);
            h.u64(counts.len() as u64);
            for &(id, count) in counts {
                h.u32(id.0);
                h.u64(count);
            }
        }
    }

    fn hash_entry(&self, h: &mut Fnv, target: TimerTarget, entry: &Entry) {
        match target {
            TimerTarget::Global => h.u8(0),
            TimerTarget::Entity(handle) => {
                h.u8(1);
                h.u32(handle.slot);
                h.u32(handle.generation);
            }
        }
        match entry.kind {
            TimerKind::Periodic(interval) => {
                h.u8(0);
                h.u64(interval);
            }
            TimerKind::Signal(event) => {
                h.u8(1);
                h.u32(event.0);
            }
            TimerKind::AbilityCooldown(slot) => {
                h.u8(2);
                h.u32(slot);
            }
        }
        h.u64(self.heap[entry.heap_index].due);
        match entry.source {
            Some(source) => {
                h.u8(1);
                h.u32(source.slot);
                h.u32(source.generation);
            }
            None => h.u8(0),
        }
        match entry.caster_house {
            Some(house) => {
                h.u8(1);
                h.u32(house.0);
            }
            None => h.u8(0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(slot: u32, generation: u32) -> TimerTarget {
        TimerTarget::Entity(SlotHandle { slot, generation })
    }

    #[test]
    fn reset_replaces_caster_and_extension_retains_it() {
        let mut timers = Timers::default();
        let target = TimerTarget::Global;
        let kind = TimerKind::Signal(EventId(1));
        timers.set_with_caster(target, kind, 3, Some(HouseId(0)), None);
        timers.set(target, kind, 5);
        let mut out = Vec::new();
        timers.take_due(5, &mut out);
        assert_eq!(out[0].caster_house, Some(HouseId(0)));
        timers.set_with_caster(target, kind, 7, Some(HouseId(1)), None);
        timers.set_with_caster(target, kind, 8, Some(HouseId(0)), None);
        out.clear();
        timers.take_due(8, &mut out);
        assert_eq!(out[0].caster_house, Some(HouseId(0)));
    }

    #[test]
    fn ability_cooldowns_are_reusable_and_do_not_dispatch_as_events() {
        let mut timers = Timers::default();
        let target = entity(5, 2);
        let cooldown = TimerKind::AbilityCooldown(3);
        let signal = TimerKind::Signal(EventId(1));
        timers.set(target, cooldown, 4);
        timers.set(target, cooldown, 7);
        timers.set(target, signal, 7);
        assert_eq!(timers.due(target, cooldown), Some(7));
        let mut out = Vec::new();
        timers.take_due(7, &mut out);
        assert_eq!(
            out,
            vec![TimerOccurrence {
                target,
                kind: signal,
                caster_house: None,
                source: None,
            }]
        );
        assert_eq!(timers.due(target, cooldown), None);
        timers.set(target, cooldown, 9);
        timers.remove_entity(SlotHandle {
            slot: 5,
            generation: 2,
        });
        assert_eq!(timers.due(entity(5, 3), cooldown), None);
        assert!(timers.heap.is_empty());
    }

    #[test]
    fn reset_replaces_deadline_without_growing_heap() {
        let mut timers = Timers::default();
        let kind = TimerKind::Signal(EventId(1));
        for due in 1..1000 {
            timers.set(entity(5, 2), kind, due);
        }
        assert_eq!(timers.heap.len(), 1);
        let mut out = Vec::new();
        timers.take_due(998, &mut out);
        assert!(out.is_empty());
        timers.take_due(999, &mut out);
        assert_eq!(
            out,
            vec![TimerOccurrence {
                target: entity(5, 2),
                kind,
                caster_house: None,
                source: None,
            }]
        );
        assert!(timers.heap.is_empty());
    }

    #[test]
    fn expired_slots_can_rearm_and_the_last_signal_releases_the_component() {
        let mut timers = Timers::default();
        let target = entity(1000, 0);
        for signal in 0..128 {
            let due = if signal == 0 { 1 } else { 3 };
            timers.set(target, TimerKind::Signal(EventId(signal)), due);
        }
        let mut out = Vec::new();
        timers.take_due(1, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(timers.entries(target)[0].heap_index, DISARMED);
        timers.set(target, TimerKind::Signal(EventId(0)), 3);
        out.clear();
        timers.take_due(3, &mut out);
        assert_eq!(out.len(), 128);
        assert_eq!(out[0].kind, TimerKind::Signal(EventId(0)));
        assert!(timers.entities.slots.is_empty());
        assert_eq!(timers.active_slots.len(), 0);
    }

    #[test]
    fn due_output_is_sorted_and_periodic_catches_up() {
        let mut timers = Timers::default();
        timers.set(entity(2, 0), TimerKind::Signal(EventId(4)), 1);
        timers.set(TimerTarget::Global, TimerKind::Signal(EventId(2)), 3);
        timers.set(TimerTarget::Global, TimerKind::Periodic(2), 1);
        let mut out = Vec::new();
        timers.take_due(3, &mut out);
        assert_eq!(
            out,
            vec![
                TimerOccurrence {
                    target: TimerTarget::Global,
                    kind: TimerKind::Periodic(2),
                    caster_house: None,
                    source: None,
                },
                TimerOccurrence {
                    target: TimerTarget::Global,
                    kind: TimerKind::Periodic(2),
                    caster_house: None,
                    source: None,
                },
                TimerOccurrence {
                    target: TimerTarget::Global,
                    kind: TimerKind::Signal(EventId(2)),
                    caster_house: None,
                    source: None,
                },
                TimerOccurrence {
                    target: entity(2, 0),
                    kind: TimerKind::Signal(EventId(4)),
                    caster_house: None,
                    source: None,
                },
            ]
        );
        assert_eq!(timers.heap[0].due, 5);
    }

    #[test]
    fn cancellation_is_generation_specific_and_handles_heap_swaps() {
        let mut timers = Timers::default();
        for slot in 0..40 {
            timers.set(
                entity(slot, 1),
                TimerKind::Signal(EventId(slot)),
                40 - u64::from(slot),
            );
        }
        timers.set(entity(10, 2), TimerKind::Signal(EventId(99)), 3);
        timers.remove_entity(SlotHandle {
            slot: 10,
            generation: 1,
        });
        timers.set(entity(20, 1), TimerKind::Signal(EventId(20)), 100);
        let mut out = Vec::new();
        timers.take_due(100, &mut out);
        assert_eq!(out.len(), 40);
        assert!(!out.iter().any(|item| item.target == entity(10, 1)));
        assert!(out.iter().any(|item| item.target == entity(10, 2)));
        assert!(timers.heap.is_empty());
    }

    #[test]
    fn periodic_overflow_and_zero_do_not_loop() {
        let mut timers = Timers::default();
        timers.set(TimerTarget::Global, TimerKind::Periodic(2), u64::MAX);
        timers.set(TimerTarget::Global, TimerKind::Periodic(0), u64::MAX);
        let mut out = Vec::new();
        timers.take_due(u64::MAX, &mut out);
        assert_eq!(out.len(), 2);
        assert!(timers.heap.is_empty());
    }
}
