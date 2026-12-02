// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::SlotHandle;

pub(super) trait SlotDeadline: Copy + Ord {
    fn owner(self) -> SlotHandle;
    fn frame(self) -> u64;
}

/// One deadline per owner slot, with the full handle checked on cancellation.
pub(super) struct SlotDeadlineHeap<T> {
    items: Vec<T>,
    indices: Vec<Option<usize>>,
}

impl<T> Default for SlotDeadlineHeap<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            indices: Vec::new(),
        }
    }
}

impl<T: SlotDeadline> SlotDeadlineHeap<T> {
    pub(super) fn len(&self) -> usize {
        self.items.len()
    }

    pub(super) fn head(&self) -> Option<T> {
        self.items.first().copied()
    }

    pub(super) fn by_slot(&self) -> impl Iterator<Item = T> + '_ {
        self.indices
            .iter()
            .flatten()
            .map(|&index| self.items[index])
    }

    fn swap(&mut self, left: usize, right: usize) {
        self.items.swap(left, right);
        self.indices[self.items[left].owner().slot as usize] = Some(left);
        self.indices[self.items[right].owner().slot as usize] = Some(right);
    }

    fn up(&mut self, mut index: usize) -> usize {
        while index > 0 {
            let parent = (index - 1) / 2;
            if self.items[parent] <= self.items[index] {
                break;
            }
            self.swap(parent, index);
            index = parent;
        }
        index
    }

    fn down(&mut self, mut index: usize) {
        loop {
            let left = index * 2 + 1;
            let right = left + 1;
            if left >= self.items.len() {
                break;
            }
            let child = if right < self.items.len() && self.items[right] < self.items[left] {
                right
            } else {
                left
            };
            if self.items[index] <= self.items[child] {
                break;
            }
            self.swap(index, child);
            index = child;
        }
    }

    pub(super) fn get(&self, owner: SlotHandle) -> Option<T> {
        let index = self.indices.get(owner.slot as usize).copied().flatten()?;
        let item = self.items[index];
        (item.owner() == owner).then_some(item)
    }

    pub(super) fn remove(&mut self, owner: SlotHandle) {
        let slot = owner.slot as usize;
        let Some(index) = self.indices.get(slot).copied().flatten() else {
            return;
        };
        if self.items[index].owner() != owner {
            return;
        }
        self.indices[slot] = None;
        self.items.swap_remove(index);
        if index < self.items.len() {
            self.indices[self.items[index].owner().slot as usize] = Some(index);
            let index = self.up(index);
            self.down(index);
        }
    }

    pub(super) fn set(&mut self, item: T) {
        let owner = item.owner();
        let slot = owner.slot as usize;
        self.remove(owner);
        if self.indices.len() <= slot {
            self.indices.resize(slot + 1, None);
        }
        assert!(
            self.indices[slot].is_none(),
            "stale deadline at reused slot"
        );
        let index = self.items.len();
        self.items.push(item);
        self.indices[slot] = Some(index);
        self.up(index);
    }

    pub(super) fn pop_due(&mut self, frame: u64) -> Option<T> {
        let item = self.head().filter(|item| item.frame() <= frame)?;
        self.remove(item.owner());
        Some(item)
    }
}
