// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Canonical cooldowns and their derived per-caster deadline index.
use crate::{
    CastActor, Sim, SlotHandle,
    hash::Fnv,
    slot_deadline::{InlineDeadline, SlotDeadline, SlotDeadlineHeap},
    storage::{BitSet, DenseSparseSet},
};
use engine_schema::AbilityId;

struct ActorCooldowns {
    actor: CastActor,
    entries: Vec<(AbilityId, u64)>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Deadline {
    due: u64,
    entity: CastActor,
}

impl SlotDeadline for Deadline {
    type Owner = CastActor;

    fn owner(self) -> CastActor {
        self.entity
    }
}
impl InlineDeadline for Deadline {
    fn frame(self) -> u64 {
        self.due
    }
}

/// Rows are authoritative; the heap only indexes each caster's earliest deadline.
#[derive(Default)]
pub(crate) struct Cooldowns {
    entities: DenseSparseSet<ActorCooldowns>,
    slots: BitSet,
    deadlines: SlotDeadlineHeap<Deadline>,
}

impl Cooldowns {
    fn due(&self, entity: impl Into<CastActor>, key: AbilityId) -> Option<u64> {
        let entity = entity.into();
        let row = self.entities.get(entity.index())?;
        if row.actor != entity {
            return None;
        }
        let index = row
            .entries
            .binary_search_by_key(&key, |entry| entry.0)
            .ok()?;
        Some(row.entries[index].1)
    }

    fn schedule(&mut self, entity: CastActor) {
        let due = self
            .entities
            .get(entity.index())
            .filter(|row| row.actor == entity)
            .and_then(|row| row.entries.iter().map(|entry| entry.1).min());
        if let Some(due) = due {
            self.deadlines.set(Deadline { due, entity });
        } else {
            self.deadlines.remove(entity);
            self.entities.remove(entity.index());
            self.slots.set(entity.index() as usize, false);
        }
    }

    fn set(&mut self, entity: impl Into<CastActor>, key: AbilityId, due: u64) {
        let entity = entity.into();
        if let Some(previous) = self.entities.get(entity.index()).map(|row| row.actor)
            && previous != entity
        {
            self.retire_all(previous);
        }
        if self.entities.get(entity.index()).is_none() {
            self.entities.insert(
                entity.index(),
                ActorCooldowns {
                    actor: entity,
                    entries: Vec::new(),
                },
            );
            self.slots.set(entity.index() as usize, true);
        }
        let row = self.entities.get_mut(entity.index()).expect("cooldown row");
        match row.entries.binary_search_by_key(&key, |entry| entry.0) {
            Ok(index) => row.entries[index].1 = due,
            Err(index) => row.entries.insert(index, (key, due)),
        }
        self.schedule(entity);
    }

    /// Remove one entity's raw deadlines so an in-place form change can keep them.
    fn detach(&mut self, entity: SlotHandle) -> Vec<(AbilityId, u64)> {
        let entity = CastActor::from(entity);
        let entries = self
            .entities
            .get(entity.index())
            .filter(|row| row.actor == entity)
            .map(|row| row.entries.clone())
            .unwrap_or_default();
        self.retire_all(entity);
        entries
    }

    fn attach(&mut self, entity: SlotHandle, entries: Vec<(AbilityId, u64)>) {
        for (key, due) in entries {
            self.set(entity, key, due);
        }
    }

    pub(crate) fn retire_all(&mut self, entity: impl Into<CastActor>) {
        let entity = entity.into();
        if self
            .entities
            .get(entity.index())
            .is_some_and(|row| row.actor == entity)
        {
            self.deadlines.remove(entity);
            self.entities.remove(entity.index());
            self.slots.set(entity.index() as usize, false);
        }
    }

    pub(crate) fn expire(&mut self, frame: u64) {
        while let Some(deadline) = self.deadlines.pop_due(frame) {
            let row = self
                .entities
                .get_mut(deadline.entity.index())
                .expect("indexed cooldown row");
            debug_assert_eq!(row.actor, deadline.entity);
            row.entries.retain(|entry| entry.1 > frame);
            self.schedule(deadline.entity);
        }
    }

    pub(crate) fn hash(&self, h: &mut Fnv) {
        h.u64(self.entities.slots.len() as u64);
        for slot in self.slots.iter_from(0) {
            let row = self
                .entities
                .get(slot as u32)
                .expect("indexed cooldown row");
            row.actor.hash_into(h);
            h.u64(row.entries.len() as u64);
            for &(key, due) in &row.entries {
                h.u32(key.0);
                h.u64(due);
            }
        }
    }
}

impl Sim {
    pub(crate) fn ability_cooldown_due(
        &self,
        caster: impl Into<CastActor>,
        ability: AbilityId,
    ) -> Option<u64> {
        self.cooldowns
            .due(
                caster,
                self.rules
                    .abilities
                    .get(ability.0 as usize)?
                    .cooldown
                    .key(ability),
            )
            .filter(|&due| due > self.frame)
    }

    pub(crate) fn set_ability_cooldown(
        &mut self,
        caster: impl Into<CastActor>,
        ability: AbilityId,
        delay: u64,
    ) {
        self.cooldowns.set(
            caster,
            self.rules.abilities[ability.0 as usize]
                .cooldown
                .key(ability),
            self.frame.saturating_add(delay),
        );
    }

    pub(crate) fn retire_ability_cooldowns(&mut self, caster: SlotHandle) {
        self.cooldowns.retire_all(caster);
    }
    pub(crate) fn detach_ability_cooldowns(&mut self, caster: SlotHandle) -> Vec<(AbilityId, u64)> {
        self.cooldowns.detach(caster)
    }
    pub(crate) fn attach_ability_cooldowns(
        &mut self,
        caster: SlotHandle,
        entries: Vec<(AbilityId, u64)>,
    ) {
        self.cooldowns.attach(caster, entries);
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
        let ability = AbilityId(0);
        let weapon = AbilityId(1);
        cooldowns.set(entity, ability, 8);
        cooldowns.set(entity, weapon, 4);
        cooldowns.set(entity, weapon, 6);
        cooldowns.expire(4);
        assert_eq!(cooldowns.due(entity, weapon), Some(6));
        cooldowns.expire(6);
        assert_eq!(cooldowns.due(entity, weapon), None);
        assert_eq!(cooldowns.due(entity, ability), Some(8));
        cooldowns.set(entity, weapon, 10);
        cooldowns.retire_all(entity);
        assert_eq!(cooldowns.due(entity, ability), None);
        assert_eq!(cooldowns.due(entity, weapon), None);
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
