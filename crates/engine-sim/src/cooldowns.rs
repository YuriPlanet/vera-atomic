// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Canonical cooldowns and their derived per-entity deadline index.
use crate::{
    Sim, SlotHandle,
    hash::Fnv,
    slot_deadline::{InlineDeadline, SlotDeadline, SlotDeadlineHeap},
    storage::{BitSet, DenseSparseSet},
};
use engine_schema::AbilityId;

/// Casts share their ability key; weapon triggers use their mounted-slot index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum CooldownKey {
    Ability(AbilityId),
    WeaponSlot(u32),
}

struct EntityCooldowns {
    generation: u32,
    entries: Vec<(CooldownKey, u64)>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Deadline {
    due: u64,
    entity: SlotHandle,
}

impl SlotDeadline for Deadline {
    type Owner = SlotHandle;

    fn owner(self) -> SlotHandle {
        self.entity
    }
}
impl InlineDeadline for Deadline {
    fn frame(self) -> u64 {
        self.due
    }
}

/// Rows are authoritative; the heap only indexes each entity's earliest deadline.
#[derive(Default)]
pub(super) struct Cooldowns {
    entities: DenseSparseSet<EntityCooldowns>,
    slots: BitSet,
    deadlines: SlotDeadlineHeap<Deadline>,
}

impl Cooldowns {
    fn due(&self, entity: SlotHandle, key: CooldownKey) -> Option<u64> {
        let row = self.entities.get(entity.slot)?;
        if row.generation != entity.generation {
            return None;
        }
        let index = row
            .entries
            .binary_search_by_key(&key, |entry| entry.0)
            .ok()?;
        Some(row.entries[index].1)
    }

    fn schedule(&mut self, entity: SlotHandle) {
        let due = self
            .entities
            .get(entity.slot)
            .filter(|row| row.generation == entity.generation)
            .and_then(|row| row.entries.iter().map(|entry| entry.1).min());
        if let Some(due) = due {
            self.deadlines.set(Deadline { due, entity });
        } else {
            self.deadlines.remove(entity);
            self.entities.remove(entity.slot);
            self.slots.set(entity.slot as usize, false);
        }
    }

    fn set(&mut self, entity: SlotHandle, key: CooldownKey, due: u64) {
        if self
            .entities
            .get(entity.slot)
            .is_some_and(|row| row.generation != entity.generation)
        {
            let generation = self.entities.get(entity.slot).unwrap().generation;
            self.retire_all(SlotHandle {
                slot: entity.slot,
                generation,
            });
        }
        if self.entities.get(entity.slot).is_none() {
            self.entities.insert(
                entity.slot,
                EntityCooldowns {
                    generation: entity.generation,
                    entries: Vec::new(),
                },
            );
            self.slots.set(entity.slot as usize, true);
        }
        let row = self.entities.get_mut(entity.slot).expect("cooldown row");
        match row.entries.binary_search_by_key(&key, |entry| entry.0) {
            Ok(index) => row.entries[index].1 = due,
            Err(index) => row.entries.insert(index, (key, due)),
        }
        self.schedule(entity);
    }

    fn retire_abilities(&mut self, entity: SlotHandle) {
        let Some(row) = self
            .entities
            .get_mut(entity.slot)
            .filter(|row| row.generation == entity.generation)
        else {
            return;
        };
        row.entries
            .retain(|entry| !matches!(entry.0, CooldownKey::Ability(_)));
        self.schedule(entity);
    }

    fn remove(&mut self, entity: SlotHandle, key: CooldownKey) {
        let Some(row) = self
            .entities
            .get_mut(entity.slot)
            .filter(|row| row.generation == entity.generation)
        else {
            return;
        };
        if let Ok(index) = row.entries.binary_search_by_key(&key, |entry| entry.0) {
            row.entries.remove(index);
            self.schedule(entity);
        }
    }

    pub(super) fn retire_all(&mut self, entity: SlotHandle) {
        if self
            .entities
            .get(entity.slot)
            .is_some_and(|row| row.generation == entity.generation)
        {
            self.deadlines.remove(entity);
            self.entities.remove(entity.slot);
            self.slots.set(entity.slot as usize, false);
        }
    }

    pub(super) fn expire(&mut self, frame: u64) {
        while let Some(deadline) = self.deadlines.pop_due(frame) {
            let row = self
                .entities
                .get_mut(deadline.entity.slot)
                .expect("indexed cooldown row");
            debug_assert_eq!(row.generation, deadline.entity.generation);
            row.entries.retain(|entry| entry.1 > frame);
            self.schedule(deadline.entity);
        }
    }

    pub(super) fn hash(&self, h: &mut Fnv) {
        h.u64(self.entities.slots.len() as u64);
        for slot in self.slots.iter_from(0) {
            let row = self
                .entities
                .get(slot as u32)
                .expect("indexed cooldown row");
            h.u32(slot as u32);
            h.u32(row.generation);
            h.u64(row.entries.len() as u64);
            for &(key, due) in &row.entries {
                match key {
                    CooldownKey::Ability(id) => {
                        h.u8(0);
                        h.u32(id.0);
                    }
                    CooldownKey::WeaponSlot(index) => {
                        h.u8(1);
                        h.u32(index);
                    }
                }
                h.u64(due);
            }
        }
    }
}

impl Sim {
    pub(super) fn ability_cooldown_due(
        &self,
        caster: SlotHandle,
        ability: AbilityId,
    ) -> Option<u64> {
        self.cooldowns
            .due(caster, CooldownKey::Ability(ability))
            .filter(|&due| due > self.frame)
    }

    pub(super) fn set_ability_cooldown(
        &mut self,
        caster: SlotHandle,
        ability: AbilityId,
        delay: u64,
    ) {
        self.cooldowns.set(
            caster,
            CooldownKey::Ability(ability),
            self.frame.saturating_add(delay),
        );
    }

    pub(super) fn retire_ability_cooldowns(&mut self, caster: SlotHandle) {
        self.cooldowns.retire_abilities(caster);
    }

    pub(super) fn weapon_cooldown_due(&self, caster: SlotHandle, weapon_index: u32) -> Option<u64> {
        self.cooldowns
            .due(caster, CooldownKey::WeaponSlot(weapon_index))
    }

    pub(super) fn set_weapon_cooldown(&mut self, caster: SlotHandle, weapon_index: u32, due: u64) {
        let key = CooldownKey::WeaponSlot(weapon_index);
        if due <= self.frame {
            self.cooldowns.remove(caster, key);
        } else {
            self.cooldowns.set(caster, key, due);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_expire_independently_and_retire_by_generation() {
        let mut cooldowns = Cooldowns::default();
        let entity = SlotHandle {
            slot: 4,
            generation: 2,
        };
        let ability = CooldownKey::Ability(AbilityId(0));
        let weapon = CooldownKey::WeaponSlot(0);
        cooldowns.set(entity, ability, 8);
        cooldowns.set(entity, weapon, 4);
        cooldowns.set(entity, weapon, 6);
        cooldowns.expire(4);
        assert_eq!(cooldowns.due(entity, weapon), Some(6));
        cooldowns.expire(6);
        assert_eq!(cooldowns.due(entity, weapon), None);
        assert_eq!(cooldowns.due(entity, ability), Some(8));
        cooldowns.set(entity, weapon, 10);
        cooldowns.retire_abilities(entity);
        assert_eq!(cooldowns.due(entity, ability), None);
        assert_eq!(cooldowns.due(entity, weapon), Some(10));
        let reused = SlotHandle {
            generation: 3,
            ..entity
        };
        cooldowns.set(reused, ability, 12);
        assert_eq!(cooldowns.due(entity, weapon), None);
        assert_eq!(cooldowns.due(reused, ability), Some(12));
        cooldowns.retire_all(reused);
        assert!(cooldowns.deadlines.head().is_none());
        assert!(cooldowns.entities.slots.is_empty());
    }
}
