// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! External entity IDs use an allocator independent of simulation storage slots.
use crate::{MAX_ENTITIES, SlotHandle};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityId(u64);
impl EntityId {
    pub fn from_wire(bits: u64) -> Option<Self> {
        ((bits as u32 as usize) < MAX_ENTITIES).then_some(Self(bits))
    }
    pub fn to_wire(self) -> u64 {
        self.0
    }
    fn index(self) -> usize {
        self.0 as u32 as usize
    }
    fn generation(self) -> u32 {
        (self.0 >> 32) as u32
    }
}
#[derive(Clone, Copy, Debug, Default)]
struct Entry {
    generation: u32,
    entity: Option<SlotHandle>,
}
#[derive(Default)]
pub(super) struct EntityRegistry {
    entries: Vec<Entry>,
    free: VecDeque<u32>,
    reverse: Vec<Option<EntityId>>,
}
impl EntityRegistry {
    pub(super) fn can_allocate(&self) -> bool {
        self.available() > 0
    }
    pub(super) fn available(&self) -> usize {
        MAX_ENTITIES - self.entries.len() + self.free.len()
    }
    pub(super) fn insert(&mut self, entity: SlotHandle) -> Option<EntityId> {
        let index = if let Some(index) = self.free.pop_front() {
            index
        } else {
            if self.entries.len() >= MAX_ENTITIES {
                return None;
            }
            let index = self.entries.len() as u32;
            self.entries.push(Entry::default());
            index
        };
        let entry = &mut self.entries[index as usize];
        debug_assert!(entry.entity.is_none());
        let id = EntityId((u64::from(entry.generation) << 32) | u64::from(index));
        entry.entity = Some(entity);
        self.reverse
            .resize(self.reverse.len().max(entity.slot as usize + 1), None);
        debug_assert!(self.reverse[entity.slot as usize].is_none());
        self.reverse[entity.slot as usize] = Some(id);
        Some(id)
    }
    pub(super) fn get(&self, id: EntityId) -> Option<SlotHandle> {
        let entry = self.entries.get(id.index())?;
        (entry.generation == id.generation())
            .then_some(entry.entity)
            .flatten()
    }
    pub(super) fn id(&self, entity: SlotHandle) -> Option<EntityId> {
        let id = self.reverse.get(entity.slot as usize).copied().flatten()?;
        (self.get(id) == Some(entity)).then_some(id)
    }
    pub(super) fn remove(&mut self, entity: SlotHandle) {
        let id = self.id(entity).expect("registered entity");
        self.reverse[entity.slot as usize] = None;
        let entry = &mut self.entries[id.index()];
        entry.entity = None;
        if let Some(next) = entry.generation.checked_add(1) {
            entry.generation = next;
            self.free.push_back(id.index() as u32);
        }
    }
    pub(super) fn hash(&self, h: &mut crate::hash::Fnv) {
        h.u64(self.entries.len() as u64);
        for entry in &self.entries {
            h.u32(entry.generation);
            if let Some(entity) = entry.entity {
                h.u8(1);
                h.u32(entity.slot);
                h.u32(entity.generation);
            } else {
                h.u8(0);
            }
        }
        h.u64(self.free.len() as u64);
        for &index in &self.free {
            h.u32(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinct_allocator_order_and_stale_ids() {
        let mut registry = EntityRegistry::default();
        let first = SlotHandle {
            slot: 0,
            generation: 0,
        };
        let second = SlotHandle {
            slot: 1,
            generation: 0,
        };
        let a = registry.insert(first).unwrap();
        let b = registry.insert(second).unwrap();
        registry.remove(first);
        registry.remove(second);
        let replacement = SlotHandle {
            slot: 1,
            generation: 1,
        };
        let c = registry.insert(replacement).unwrap();
        assert_ne!(c.index(), replacement.slot as usize);
        assert_eq!(registry.get(a), None);
        assert_eq!(registry.get(b), None);
        assert_eq!(registry.get(c), Some(replacement));
        assert_eq!(registry.id(replacement), Some(c));
        assert!(EntityId::from_wire(MAX_ENTITIES as u64).is_none());
    }
}
