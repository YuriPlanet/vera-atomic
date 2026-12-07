// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::{SlotHandle, hash, storage::DenseSparseSet};

#[derive(Clone, Copy)]
struct Entry {
    factory: SlotHandle,
    previous: Option<SlotHandle>,
    next: Option<SlotHandle>,
    cursor: usize,
    restart: bool,
}

/// Generation-checked FIFO of factories with local fee changes.
#[derive(Default)]
pub(super) struct LocalWake {
    entries: DenseSparseSet<Entry>,
    head: Option<SlotHandle>,
    tail: Option<SlotHandle>,
}

impl LocalWake {
    fn entry(&self, factory: SlotHandle) -> Option<Entry> {
        self.entries
            .get(factory.slot)
            .copied()
            .filter(|entry| entry.factory == factory)
    }

    fn entry_mut(&mut self, factory: SlotHandle) -> Option<&mut Entry> {
        self.entries
            .get_mut(factory.slot)
            .filter(|entry| entry.factory == factory)
    }

    fn append(&mut self, mut entry: Entry) {
        let factory = entry.factory;
        entry.previous = self.tail;
        entry.next = None;
        if let Some(tail) = self.tail {
            self.entry_mut(tail).expect("local wake tail").next = Some(factory);
        } else {
            self.head = Some(factory);
        }
        self.tail = Some(factory);
        self.entries.insert(factory.slot, entry);
    }

    pub(super) fn wake(&mut self, factory: SlotHandle) {
        if let Some(entry) = self.entry_mut(factory) {
            if entry.cursor != 0 {
                entry.restart = true;
            }
            return;
        }
        // A replacement generation never inherits the previous pending work.
        if let Some(old) = self.entries.get(factory.slot).copied() {
            self.remove(old.factory);
        }
        self.append(Entry {
            factory,
            previous: None,
            next: None,
            cursor: 0,
            restart: false,
        });
    }

    pub(super) fn remove(&mut self, factory: SlotHandle) {
        let Some(entry) = self.entry(factory) else {
            return;
        };
        if let Some(previous) = entry.previous {
            self.entry_mut(previous).expect("local wake previous").next = entry.next;
        } else {
            self.head = entry.next;
        }
        if let Some(next) = entry.next {
            self.entry_mut(next).expect("local wake next").previous = entry.previous;
        } else {
            self.tail = entry.previous;
        }
        self.entries.remove(factory.slot);
    }

    pub(super) fn head(&self) -> Option<(SlotHandle, usize)> {
        let factory = self.head?;
        Some((factory, self.entry(factory)?.cursor))
    }

    /// A budget-exhausted attempt keeps its cursor and yields to other factories.
    pub(super) fn defer(&mut self, factory: SlotHandle) {
        if let Some(entry) = self.entry(factory) {
            self.remove(factory);
            self.append(entry);
        }
    }

    /// Rotate one processed ability behind other factories.
    pub(super) fn advance(&mut self, factory: SlotHandle, ability_count: usize) {
        let Some(mut entry) = self.entry(factory) else {
            return;
        };
        self.remove(factory);
        entry.cursor += 1;
        if entry.cursor >= ability_count {
            if !entry.restart {
                return;
            }
            entry.cursor = 0;
            entry.restart = false;
        }
        self.append(entry);
    }

    pub(super) fn hash(&self, h: &mut hash::Fnv) {
        let mut next = self.head;
        while let Some(factory) = next {
            let entry = self.entry(factory).expect("linked local wake");
            h.u8(1);
            h.u32(factory.slot);
            h.u32(factory.generation);
            h.u64(entry.cursor as u64);
            h.u8(entry.restart as u8);
            next = entry.next;
        }
        h.u8(0);
    }
}
