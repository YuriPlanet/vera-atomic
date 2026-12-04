// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Legacy cooldown ownership, preserving the existing hash and deadline layout.
use crate::{
    Sim, SlotHandle,
    hash::Fnv,
    timers::{TimerKind, TimerTarget},
};
use engine_schema::AbilityId;

#[derive(Default)]
struct AbilityCooldowns {
    generation: u32,
    entries: Vec<(AbilityId, u64)>,
}

/// Active and queued casts share an ability key; weapons use a mounted-slot key.
/// Both keys include the caster's slot and generation. Cast cooldowns use the
/// configured delay directly; weapon callers supply the ROF-adjusted deadline.
/// RechargeSpeed and BuildSpeed affect their respective charge clocks, not these
/// stored deadlines. The physical stores preserve the current hash and timer order.
#[derive(Default)]
pub(super) struct Cooldowns {
    abilities: Vec<Option<AbilityCooldowns>>,
}

impl Cooldowns {
    fn due(&self, caster: SlotHandle, ability: AbilityId, frame: u64) -> Option<u64> {
        self.entries(caster)?
            .iter()
            .find(|&&(id, due)| id == ability && due > frame)
            .map(|&(_, due)| due)
    }

    fn due_indexed(&self, caster: SlotHandle, ability: AbilityId, frame: u64) -> Option<u64> {
        let entries = self.entries(caster)?;
        let index = entries.binary_search_by_key(&ability, |&(id, _)| id).ok()?;
        Some(entries[index].1).filter(|&due| due > frame)
    }

    fn entries(&self, caster: SlotHandle) -> Option<&[(AbilityId, u64)]> {
        Some(
            &self
                .abilities
                .get(caster.slot as usize)?
                .as_ref()
                .filter(|c| c.generation == caster.generation)?
                .entries,
        )
    }

    fn set(&mut self, caster: SlotHandle, ability: AbilityId, frame: u64, due: u64) {
        let index = caster.slot as usize;
        if self.abilities.len() <= index {
            self.abilities.resize_with(index + 1, || None);
        }
        let c = self.abilities[index].get_or_insert_with(|| AbilityCooldowns {
            generation: caster.generation,
            entries: Vec::new(),
        });
        if c.generation != caster.generation {
            *c = AbilityCooldowns {
                generation: caster.generation,
                entries: Vec::new(),
            };
        }
        c.entries.retain(|&(_, due)| due > frame);
        match c.entries.binary_search_by_key(&ability, |&(id, _)| id) {
            Ok(i) => c.entries[i].1 = due,
            Err(i) => c.entries.insert(i, (ability, due)),
        }
    }

    fn retire(&mut self, caster: SlotHandle) {
        if let Some(slot) = self.abilities.get_mut(caster.slot as usize) {
            *slot = None;
        }
    }

    pub(super) fn hash(&self, h: &mut Fnv) {
        h.u64(self.abilities.len() as u64);
        for cooldown in &self.abilities {
            if let Some(c) = cooldown {
                h.u8(1);
                h.u32(c.generation);
                h.u64(c.entries.len() as u64);
                for &(id, due) in &c.entries {
                    h.u32(id.0);
                    h.u64(due);
                }
            } else {
                h.u8(0);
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
        self.abilities.cooldowns.due(caster, ability, self.frame)
    }

    pub(super) fn observed_ability_cooldown_due(
        &self,
        caster: SlotHandle,
        ability: AbilityId,
    ) -> Option<u64> {
        self.abilities
            .cooldowns
            .due_indexed(caster, ability, self.frame)
    }

    pub(super) fn set_ability_cooldown(
        &mut self,
        caster: SlotHandle,
        ability: AbilityId,
        delay: u64,
    ) {
        self.abilities.cooldowns.set(
            caster,
            ability,
            self.frame,
            self.frame.saturating_add(delay),
        );
    }

    pub(super) fn retire_ability_cooldowns(&mut self, caster: SlotHandle) {
        self.abilities.cooldowns.retire(caster);
    }

    pub(super) fn weapon_cooldown_due(&self, caster: SlotHandle, weapon_index: u32) -> Option<u64> {
        self.timers.due(
            TimerTarget::Entity(caster),
            TimerKind::AbilityCooldown(weapon_index),
        )
    }

    pub(super) fn set_weapon_cooldown(&mut self, caster: SlotHandle, weapon_index: u32, due: u64) {
        self.timers.set(
            TimerTarget::Entity(caster),
            TimerKind::AbilityCooldown(weapon_index),
            due,
        );
    }
}
