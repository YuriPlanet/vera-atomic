// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Authoritative health and one ordered damage transaction at a time.

use super::events::{Bucket, Event};
use super::hash::Fnv;
use super::{EntityId, Sim, SlotHandle, SlotTarget};
use engine_schema::{ModifierKind, WarheadId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Phase {
    PreTake,
    PreFatal,
    PostTake,
    Death,
}

#[derive(Clone, Copy)]
pub(super) struct Hit {
    pub(super) source: Option<SlotHandle>,
    pub(super) target: SlotHandle,
    pub(super) damage: i64,
    pub(super) warhead: Option<WarheadId>,
    pub(super) depth: u8,
}

#[derive(Default)]
pub(super) struct Damage {
    pub(super) pending: Vec<Hit>,
    pub(super) remaining: i64,
    pub(super) prevent_death: bool,
}

fn scale_damage(value: i64, factor: i64) -> i64 {
    let scaled = (i128::from(value) * i128::from(factor)) / (1i128 << 32);
    scaled.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

impl Damage {
    pub(super) fn hash(&self, hash: &mut Fnv) {
        hash.u64(self.pending.len() as u64);
        for hit in &self.pending {
            if let Some(source) = hit.source {
                hash.u8(1);
                hash.u32(source.slot);
                hash.u32(source.generation);
            } else {
                hash.u8(0);
            }
            hash.u32(hit.target.slot);
            hash.u32(hit.target.generation);
            hash.i64(hit.damage);
            hash.u8(hit.depth);
            if let Some(warhead) = hit.warhead {
                hash.u8(1);
                hash.u32(warhead.0);
            } else {
                hash.u8(0);
            }
        }
    }
}

impl Sim {
    /// Current and maximum health of a living entity with a vitality component.
    pub fn health(&self, entity: EntityId) -> Option<(i64, i64)> {
        let handle = self.registry.get(entity)?;
        let template = self.template_slot(handle)?;
        let max = self.rules.templates()[template.0 as usize].max_hp?;
        self.entities.health.get(handle.slot).map(|&hp| (hp, max))
    }

    pub(super) fn resolve_damage(&mut self, frame_derived: &mut usize, fused: &mut bool) {
        let mut queue = std::mem::take(&mut self.damage.pending);
        let mut cursor = 0;
        while cursor < queue.len() && !*fused {
            let hit = queue[cursor];
            cursor += 1;
            self.apply_hit(hit, frame_derived, fused);
            queue.append(&mut self.damage.pending);
        }
        queue.clear();
        self.damage.pending = queue;
    }

    fn apply_hit(&mut self, hit: Hit, frame_derived: &mut usize, fused: &mut bool) {
        let Some(template) = self.template_slot(hit.target) else {
            return;
        };
        let entity = &self.rules.templates()[template.0 as usize];
        let Some(max_hp) = entity.max_hp else {
            return;
        };
        let response = self.rules.damage_response(hit.warhead, entity.armor);
        let firepower = hit
            .source
            .filter(|&source| self.is_alive_slot(source))
            .map_or(1 << 32, |source| {
                self.entities
                    .modifiers
                    .factor(source, ModifierKind::WeaponDamage)
            });
        let damage_taken = self
            .entities
            .modifiers
            .factor(hit.target, ModifierKind::DamageTaken);
        let powered = scale_damage(hit.damage, firepower);
        let armored = scale_damage(powered, response.factor);
        let pending = scale_damage(armored, damage_taken);
        if pending == 0 {
            return;
        }
        self.damage.remaining = pending;
        self.damage.prevent_death = false;
        self.damage_event(hit, Phase::PreTake, frame_derived, fused);
        let Some(&old) = self.entities.health.get(hit.target.slot) else {
            return;
        };
        if self.damage.remaining >= old {
            self.damage_event(hit, Phase::PreFatal, frame_derived, fused);
        }
        let minimum = i128::from(self.damage.prevent_death);
        let next = (i128::from(old) - i128::from(self.damage.remaining))
            .clamp(minimum, i128::from(max_hp)) as i64;
        if next != old {
            self.entities.health.insert(hit.target.slot, next);
            self.damage_event(hit, Phase::PostTake, frame_derived, fused);
        }
        if next == 0 {
            self.damage_event(hit, Phase::Death, frame_derived, fused);
            self.despawn_entity(hit.target);
        }
    }

    fn damage_event(
        &mut self,
        hit: Hit,
        phase: Phase,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        if *fused {
            return;
        }
        self.drain(
            Event {
                bucket: Some(Bucket::Damage(phase)),
                subject: SlotTarget::Entity(hit.target),
                source: hit.source,
                target: Some(hit.target),
                depth: hit.depth,
            },
            &[],
            frame_derived,
            fused,
        );
    }
}
