// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct LaneHandle {
    pub(crate) slot: u32,
    pub(crate) generation: u32,
}

#[derive(Default)]
struct LaneSlot {
    generation: u32,
    key: Option<QueueKey>,
}

struct EntityLanes {
    managers: Vec<(SlotHandle, QueueManagerId, LaneHandle)>,
}

/// Active queue names resolve to recyclable lane slots. Entity rows are keyed
/// by slot and retain the owner's generation; House rows are direct by manager.
#[derive(Default)]
pub(super) struct LaneRegistry {
    slots: Vec<LaneSlot>,
    free: Vec<u32>,
    entities: storage::DenseSparseSet<EntityLanes>,
    houses: Vec<Vec<Option<LaneHandle>>>,
}

impl LaneRegistry {
    pub(super) fn lookup(&self, key: QueueKey) -> Option<LaneHandle> {
        let handle = match key {
            QueueKey::Entity(owner, manager) => {
                let row = self.entities.get(owner.slot)?;
                row.managers
                    .binary_search_by_key(&(owner, manager), |entry| (entry.0, entry.1))
                    .ok()
                    .map(|index| row.managers[index].2)?
            }
            QueueKey::House(house, manager) => *self
                .houses
                .get(house.0 as usize)?
                .get(manager.0 as usize)?
                .as_ref()?,
        };
        self.matches(handle, key).then_some(handle)
    }

    pub(super) fn matches(&self, handle: LaneHandle, key: QueueKey) -> bool {
        self.slots
            .get(handle.slot as usize)
            .is_some_and(|slot| slot.generation == handle.generation && slot.key == Some(key))
    }

    pub(super) fn key(&self, handle: LaneHandle) -> Option<QueueKey> {
        let slot = self.slots.get(handle.slot as usize)?;
        (slot.generation == handle.generation)
            .then_some(slot.key)
            .flatten()
    }

    pub(super) fn ensure(&mut self, key: QueueKey) -> Option<LaneHandle> {
        if let Some(handle) = self.lookup(key) {
            return Some(handle);
        }
        let index = match self.free.pop() {
            Some(index) => index,
            None => {
                let index = u32::try_from(self.slots.len()).ok()?;
                self.slots.push(LaneSlot::default());
                index
            }
        };
        let slot = &mut self.slots[index as usize];
        debug_assert!(slot.key.is_none());
        slot.key = Some(key);
        let handle = LaneHandle {
            slot: index,
            generation: slot.generation,
        };
        match key {
            QueueKey::Entity(owner, manager) => {
                if self.entities.get(owner.slot).is_none() {
                    self.entities.insert(
                        owner.slot,
                        EntityLanes {
                            managers: Vec::new(),
                        },
                    );
                }
                let row = self.entities.get_mut(owner.slot).expect("lane owner");
                let index = row
                    .managers
                    .binary_search_by_key(&(owner, manager), |entry| (entry.0, entry.1))
                    .expect_err("new manager lane");
                row.managers.insert(index, (owner, manager, handle));
            }
            QueueKey::House(house, manager) => {
                let house = house.0 as usize;
                if self.houses.len() <= house {
                    self.houses.resize_with(house + 1, Vec::new);
                }
                let row = &mut self.houses[house];
                let manager = manager.0 as usize;
                if row.len() <= manager {
                    row.resize(manager + 1, None);
                }
                row[manager] = Some(handle);
            }
        }
        Some(handle)
    }

    pub(super) fn entity_lanes(&self, owner: SlotHandle) -> Vec<LaneHandle> {
        self.entities.get(owner.slot).map_or_else(Vec::new, |row| {
            row.managers
                .iter()
                .filter(|entry| entry.0 == owner)
                .map(|entry| entry.2)
                .collect()
        })
    }

    pub(super) fn release(&mut self, handle: LaneHandle) {
        let Some(key) = self.key(handle) else { return };
        match key {
            QueueKey::Entity(owner, manager) => {
                let row = self.entities.get_mut(owner.slot).expect("lane owner");
                let index = row
                    .managers
                    .binary_search_by_key(&(owner, manager), |entry| (entry.0, entry.1))
                    .expect("registered lane");
                assert_eq!(row.managers.remove(index).2, handle);
                if row.managers.is_empty() {
                    self.entities.remove(owner.slot);
                }
            }
            QueueKey::House(house, manager) => {
                self.houses[house.0 as usize][manager.0 as usize] = None;
            }
        }
        let slot = &mut self.slots[handle.slot as usize];
        slot.key = None;
        if let Some(generation) = slot.generation.checked_add(1) {
            slot.generation = generation;
            self.free.push(handle.slot);
        }
    }

    pub(super) fn hash(&self, h: &mut hash::Fnv) {
        h.u64(self.slots.len() as u64);
        for slot in &self.slots {
            h.u32(slot.generation);
            h.u8(slot.key.is_some() as u8);
        }
        h.u64(self.free.len() as u64);
        for &slot in &self.free {
            h.u32(slot);
        }
    }
}
