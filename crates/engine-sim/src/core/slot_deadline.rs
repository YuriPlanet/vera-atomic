// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::{SlotHandle, operation_store::OperationHandle};

pub(crate) trait DirectSlot: Copy + Eq {
    fn slot(self) -> usize;
}

impl DirectSlot for SlotHandle {
    fn slot(self) -> usize {
        self.slot as usize
    }
}

impl DirectSlot for OperationHandle {
    fn slot(self) -> usize {
        self.slot as usize
    }
}

pub(crate) trait SlotDeadline: Copy + Ord {
    type Owner: DirectSlot;
    fn owner(self) -> Self::Owner;
}

pub(crate) trait InlineDeadline: SlotDeadline {
    fn frame(self) -> u64;
}

impl SlotDeadline for OperationHandle {
    type Owner = OperationHandle;

    fn owner(self) -> Self::Owner {
        self
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct EntityDeadline {
    pub(crate) due: u64,
    pub(crate) owner: SlotHandle,
}
impl SlotDeadline for EntityDeadline {
    type Owner = SlotHandle;

    fn owner(self) -> SlotHandle {
        self.owner
    }
}
impl InlineDeadline for EntityDeadline {
    fn frame(self) -> u64 {
        self.due
    }
}

/// One deadline per owner slot, with the full handle checked on cancellation.
pub(crate) struct SlotDeadlineHeap<T> {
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
    pub(crate) fn len(&self) -> usize {
        self.items.len()
    }

    pub(crate) fn head(&self) -> Option<T> {
        self.items.first().copied()
    }

    fn swap(&mut self, left: usize, right: usize) {
        self.items.swap(left, right);
        self.indices[self.items[left].owner().slot()] = Some(left);
        self.indices[self.items[right].owner().slot()] = Some(right);
    }

    fn up_by<K: Ord>(&mut self, mut index: usize, key: &impl Fn(T) -> K) -> usize {
        while index > 0 {
            let parent = (index - 1) / 2;
            if key(self.items[parent]) <= key(self.items[index]) {
                break;
            }
            self.swap(parent, index);
            index = parent;
        }
        index
    }

    fn down_by<K: Ord>(&mut self, mut index: usize, key: &impl Fn(T) -> K) {
        loop {
            let left = index * 2 + 1;
            let right = left + 1;
            if left >= self.items.len() {
                break;
            }
            let child =
                if right < self.items.len() && key(self.items[right]) < key(self.items[left]) {
                    right
                } else {
                    left
                };
            if key(self.items[index]) <= key(self.items[child]) {
                break;
            }
            self.swap(index, child);
            index = child;
        }
    }

    pub(crate) fn get(&self, owner: T::Owner) -> Option<T> {
        let index = self.indices.get(owner.slot()).copied().flatten()?;
        let item = self.items[index];
        (item.owner() == owner).then_some(item)
    }

    pub(crate) fn remove(&mut self, owner: T::Owner)
    where
        T: InlineDeadline,
    {
        self.remove_by(owner, |item| item);
    }

    pub(crate) fn remove_by<K: Ord>(&mut self, owner: T::Owner, key: impl Fn(T) -> K) {
        let slot = owner.slot();
        let Some(index) = self.indices.get(slot).copied().flatten() else {
            return;
        };
        if self.items[index].owner() != owner {
            return;
        }
        self.indices[slot] = None;
        self.items.swap_remove(index);
        if index < self.items.len() {
            self.indices[self.items[index].owner().slot()] = Some(index);
            let index = self.up_by(index, &key);
            self.down_by(index, &key);
        }
    }

    pub(crate) fn set(&mut self, item: T)
    where
        T: InlineDeadline,
    {
        self.set_by(item, |item| item);
    }

    pub(crate) fn set_by<K: Ord>(&mut self, item: T, key: impl Fn(T) -> K) {
        let owner = item.owner();
        let slot = owner.slot();
        self.remove_by(owner, &key);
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
        self.up_by(index, &key);
    }

    pub(crate) fn pop_due(&mut self, frame: u64) -> Option<T>
    where
        T: InlineDeadline,
    {
        let item = self.head().filter(|item| item.frame() <= frame)?;
        self.remove(item.owner());
        Some(item)
    }

    pub(crate) fn pop_due_by<K: Ord>(
        &mut self,
        frame: u64,
        due: impl Fn(T) -> u64,
        key: impl Fn(T) -> K,
    ) -> Option<T> {
        let item = self.head().filter(|&item| due(item) <= frame)?;
        self.remove_by(item.owner(), key);
        Some(item)
    }
}
