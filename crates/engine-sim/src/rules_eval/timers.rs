// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Due-frame scheduler with one indexed heap node per active timer.

use super::{
    EventId, HouseId, SlotHandle,
    hash::Fnv,
    storage::{DenseSparseSet, ScopedTags},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum TimerTarget {
    Global,
    House(HouseId),
    Entity(SlotHandle),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum TimerKind {
    Periodic(u64),
    Signal(EventId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TimerOccurrence {
    pub(crate) target: TimerTarget,
    pub(crate) kind: TimerKind,
    pub(crate) caster_house: Option<HouseId>,
    pub(crate) source: Option<SlotHandle>,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Origin {
    remaining: Option<u64>,
    caster_house: Option<HouseId>,
    source: Option<SlotHandle>,
}

impl From<()> for Origin {
    fn from(_: ()) -> Self {
        Self::default()
    }
}

#[derive(Clone, Copy)]
struct Entry<P> {
    generation: u32,
    kind: TimerKind,
    heap_index: usize,
    payload: P,
}

const DISARMED: usize = usize::MAX;

#[derive(Default)]
struct Entries<P> {
    by_key: Vec<Entry<P>>,
    active: usize,
}

impl<P> Entries<P> {
    fn disarm(&mut self, index: usize) {
        self.by_key[index].heap_index = DISARMED;
        self.active -= 1;
        // Compact in bulk. Removing each entry would shift the remaining due
        // timers once per deadline when many signals share a target.
        if self.by_key.len() > 2 * self.active {
            self.by_key.retain(|entry| entry.heap_index != DISARMED);
        }
    }

    fn active(&self) -> impl Iterator<Item = &Entry<P>> {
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
pub(crate) struct Schedule<P> {
    // Up to MAX_PLAYERS rows, allocated only on the first house signal.
    houses: Vec<HouseTimers<P>>,
    global: Entries<P>,
    entities: DenseSparseSet<Entries<P>>,
    active_slots: ScopedTags,
    heap: Vec<Node>,
    cancelled: Vec<TimerKind>,
    global_counts: Vec<(EventId, u64)>,
    entity_counts: DenseSparseSet<(u32, Vec<(EventId, u64)>)>,
    count_slots: ScopedTags,
}

#[derive(Default)]
struct HouseTimers<P> {
    entries: Entries<P>,
    counts: Vec<(EventId, u64)>,
}
pub(crate) type Timers = Schedule<Origin>;
/// Status deadlines have no source payload and never record signal dispatches.
pub(crate) type StatusDeadlines = Schedule<()>;

impl<P: Copy + Default + Into<Origin>> Schedule<P> {
    pub(crate) fn due(&self, target: TimerTarget, kind: TimerKind) -> Option<u64> {
        let index = self.find(target, kind).ok()?;
        let heap_index = self.entries(target)[index].heap_index;
        (heap_index != DISARMED).then(|| self.heap[heap_index].due)
    }

    pub(crate) fn cancel(&mut self, target: TimerTarget, kind: TimerKind) {
        self.remove(target, kind);
    }

    fn key(target: TimerTarget, kind: TimerKind) -> (u32, TimerKind) {
        let generation = match target {
            TimerTarget::Global | TimerTarget::House(_) => 0,
            TimerTarget::Entity(handle) => handle.generation,
        };
        (generation, kind)
    }

    fn entries(&self, target: TimerTarget) -> &[Entry<P>] {
        match target {
            TimerTarget::Global => &self.global.by_key,
            TimerTarget::House(h) => self
                .houses
                .get(h.0 as usize)
                .map_or(&[], |row| &row.entries.by_key),
            TimerTarget::Entity(handle) => self
                .entities
                .get(handle.slot)
                .map_or(&[], |entries| &entries.by_key),
        }
    }

    fn house_mut(&mut self, h: HouseId) -> &mut HouseTimers<P> {
        debug_assert!(h.0 < crate::MAX_PLAYERS);
        let index = h.0 as usize;
        if index >= self.houses.len() {
            self.houses.resize_with(index + 1, HouseTimers::default);
        }
        &mut self.houses[index]
    }
    fn entries_mut(&mut self, target: TimerTarget) -> &mut Entries<P> {
        match target {
            TimerTarget::Global => &mut self.global,
            TimerTarget::House(h) => &mut self.house_mut(h).entries,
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

    pub(crate) fn set(&mut self, target: TimerTarget, kind: TimerKind, due: u64) {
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
                entries.by_key[index].payload = P::default();
            }
            Err(index) => entries.by_key.insert(
                index,
                Entry {
                    generation: Self::key(target, kind).0,
                    kind,
                    heap_index,
                    payload: P::default(),
                },
            ),
        }
        entries.active += 1;
        self.heap.push(Node { due, target, kind });
        self.sift_up(heap_index);
    }

    pub(crate) fn remove_entity(&mut self, entity: SlotHandle) {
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

    pub(crate) fn peek_due(&self, frame: u64) -> Option<(u64, TimerTarget, TimerKind)> {
        self.heap
            .first()
            .filter(|node| node.due <= frame)
            .map(|node| (node.due, node.target, node.kind))
    }

    pub(crate) fn pop_due(&mut self, frame: u64) -> Option<(u64, TimerTarget, TimerKind)> {
        let node = self.peek_due(frame)?;
        self.remove(node.1, node.2);
        Some(node)
    }

    pub(crate) fn due_count(&self, frame: u64) -> usize {
        self.heap.iter().filter(|node| node.due <= frame).count()
    }

    pub(crate) fn take_due(&mut self, frame: u64, out: &mut Vec<TimerOccurrence>) {
        let start = out.len();
        while let Some(node) = self.heap.first().copied().filter(|node| node.due <= frame) {
            let entry = &self.entries(node.target)
                [self.find(node.target, node.kind).expect("active timer")];
            let Origin {
                remaining: _,
                caster_house,
                source,
            } = entry.payload.into();
            out.push(TimerOccurrence {
                target: node.target,
                kind: node.kind,
                caster_house,
                source,
            });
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

    pub(crate) fn hash(&self, h: &mut Fnv) {
        h.u64(self.heap.len() as u64);
        for entry in self.global.active() {
            self.hash_entry(h, TimerTarget::Global, entry);
        }
        for (i, house) in self.houses.iter().enumerate() {
            for entry in house.entries.active() {
                self.hash_entry(h, TimerTarget::House(HouseId(i as u32)), entry);
            }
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
        let counts = self
            .houses
            .iter()
            .enumerate()
            .filter(|(_, house)| !house.counts.is_empty());
        h.u64((self.count_slots.len() + counts.clone().count()) as u64);
        for (i, house) in counts {
            crate::CastActor::House(HouseId(i as u32)).hash_into(h);
            h.u64(house.counts.len() as u64);
            for &(id, count) in &house.counts {
                h.u32(id.0);
                h.u64(count);
            }
        }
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

    fn hash_entry(&self, h: &mut Fnv, target: TimerTarget, entry: &Entry<P>) {
        match target {
            TimerTarget::Global => h.u8(0),
            TimerTarget::House(house) => {
                h.u8(2);
                h.u32(house.0);
            }
            TimerTarget::Entity(handle) => {
                h.u8(1);
                h.u32(handle.slot);
                h.u32(handle.generation);
            }
        }
        let origin: Origin = entry.payload.into();
        match entry.kind {
            TimerKind::Periodic(interval) => {
                h.u8(0);
                h.u64(interval);
            }
            TimerKind::Signal(event) => {
                h.u8(if origin.remaining.is_some() { 2 } else { 1 });
                h.u32(event.0);
            }
        }
        h.u64(origin.remaining.unwrap_or(self.heap[entry.heap_index].due));
        match origin.source {
            Some(source) => {
                h.u8(1);
                h.u32(source.slot);
                h.u32(source.generation);
            }
            None => h.u8(0),
        }
        match origin.caster_house {
            Some(house) => {
                h.u8(1);
                h.u32(house.0);
            }
            None => h.u8(0),
        }
    }
}

impl Schedule<Origin> {
    pub(crate) fn time_left(
        &self,
        house: HouseId,
        event: EventId,
        now: u64,
    ) -> Option<(u64, bool)> {
        let target = TimerTarget::House(house);
        let kind = TimerKind::Signal(event);
        let i = self.find(target, kind).ok()?;
        let held = self.entries(target)[i].payload.remaining;
        Some((
            held.unwrap_or(self.due(target, kind)?.saturating_sub(now)),
            held.is_some(),
        ))
    }
    /// Keep one indexed heap entry. The payload owns the remaining duration
    /// only while paused. Reset replaces the payload, cancel removes the entry.
    pub(crate) fn edit_signal(
        &mut self,
        target: TimerTarget,
        kind: TimerKind,
        now: u64,
        extend: u64,
        pause: Option<bool>,
    ) {
        let Some(due) = self.due(target, kind) else {
            return;
        };
        let i = self.find(target, kind).expect("active signal");
        let held = self.entries(target)[i].payload.remaining;
        let paused = pause.unwrap_or(held.is_some());
        if extend == 0 && paused == held.is_some() {
            return;
        }
        let left = held
            .unwrap_or_else(|| due.saturating_sub(now))
            .saturating_add(extend);
        self.entries_mut(target).by_key[i].payload.remaining = paused.then_some(left);
        self.set(
            target,
            kind,
            if paused {
                u64::MAX
            } else {
                now.saturating_add(left)
            },
        );
    }

    pub(crate) fn set_with_caster(
        &mut self,
        target: TimerTarget,
        kind: TimerKind,
        due: u64,
        caster_house: Option<HouseId>,
        source: Option<SlotHandle>,
    ) {
        self.set(target, kind, due);
        let index = self.find(target, kind).expect("timer just set");
        self.entries_mut(target).by_key[index].payload = Origin {
            remaining: None,
            caster_house,
            source,
        };
    }
    pub(crate) fn triggered(&self, target: TimerTarget, id: EventId) -> u64 {
        let counts = match target {
            TimerTarget::Global => Some(&self.global_counts),
            TimerTarget::House(h) => self.houses.get(h.0 as usize).map(|row| &row.counts),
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

    pub(crate) fn record_dispatch(&mut self, target: TimerTarget, id: EventId) {
        let counts = match target {
            TimerTarget::Global => &mut self.global_counts,
            TimerTarget::House(h) => &mut self.house_mut(h).counts,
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
    #[test]
    fn indexed_deadlines_match_general_timers_through_resets_and_reuse() {
        let mut queue = StatusDeadlines::default();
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
