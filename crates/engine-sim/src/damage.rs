// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Authoritative health and one ordered damage transaction at a time.

use super::events::{Bucket, Event};
use super::hash::Fnv;
use super::{EntityId, HouseId, Sim, SlotHandle, SlotTarget};
use engine_schema::{CounterId, ModifierKind, WarheadId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Phase {
    PreArmor,
    PreTake,
    PreFatal,
    PostTake,
    PostDeal,
    Death,
}

#[derive(Clone, Copy)]
pub(super) struct Hit {
    pub(super) source: Option<SlotHandle>,
    pub(super) caster_house: Option<HouseId>,
    pub(super) target: SlotHandle,
    pub(super) damage: i64,
    pub(super) firepower: Option<i64>,
    pub(super) elevation: i64,
    pub(super) warhead: Option<WarheadId>,
    pub(super) depth: u8,
    pub(super) chain: Option<usize>,
    // Wave-local scheduler scratch: drained within the step before state_hash.
    pub(super) sequence_parent: Option<usize>,
}

#[derive(Clone, Copy, Default)]
pub(super) struct ChainStatus {
    pub(super) derived: usize,
    pub(super) stopped: bool,
}

#[derive(Default)]
pub(super) struct ChainProgress {
    pub(super) token: Option<usize>,
    pub(super) status: ChainStatus,
}

impl ChainProgress {
    pub(super) fn token(&mut self, damage: &mut Damage) -> usize {
        *self.token.get_or_insert_with(|| {
            let token = damage.chains.len();
            damage.chains.push(self.status);
            token
        })
    }
}

#[derive(Default)]
pub(super) struct Damage {
    pub(super) context_active: bool,
    pub(super) pending: Vec<Hit>,
    pub(super) chains: Vec<ChainStatus>,
    // Frame-local scratch for a root's suffix; always empty outside its barrier.
    pub(super) root_hits: Vec<Hit>,
    pub(super) raw: i64,
    pub(super) absorbed: i64,
    pub(super) remaining: i64,
    pub(super) warhead: Option<WarheadId>,
    pub(super) prevent_death: bool,
    // Ordered damage rules read earlier stages from this transaction overlay.
    pub(super) stage_counters: Vec<((SlotTarget, CounterId), i64)>,
    // Reused only within a bucket commit.
    pub(super) elevation_factors: Vec<i64>,
}

fn scale_damage(value: i64, factor: i64) -> i64 {
    let scaled = (i128::from(value) * i128::from(factor)) / (1i128 << 32);
    scaled.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

impl Damage {
    pub(super) fn stage_counter(&self, target: SlotTarget, id: CounterId) -> Option<i64> {
        let index = self
            .stage_counters
            .binary_search_by_key(&(target, id), |entry| entry.0)
            .ok()?;
        Some(self.stage_counters[index].1)
    }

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
            if let Some(house) = hit.caster_house {
                hash.u8(1);
                hash.u32(house.0);
            } else {
                hash.u8(0);
            }
            hash.u32(hit.target.slot);
            hash.u32(hit.target.generation);
            hash.i64(hit.damage);
            if let Some(firepower) = hit.firepower {
                hash.u8(1);
                hash.i64(firepower);
            } else {
                hash.u8(0);
            }
            hash.i64(hit.elevation);
            hash.u8(hit.depth);
            if let Some(warhead) = hit.warhead {
                hash.u8(1);
                hash.u32(warhead.0);
            } else {
                hash.u8(0);
            }
            if let Some(chain) = hit.chain {
                hash.u8(1);
                hash.u64(chain as u64);
            } else {
                hash.u8(0);
            }
        }
        hash.u64(self.chains.len() as u64);
        for chain in &self.chains {
            hash.u64(chain.derived as u64);
            hash.u8(u8::from(chain.stopped));
        }
    }
}

impl Sim {
    fn weapon_damage_factor(&self, source: SlotHandle) -> i64 {
        self.combined_modifier(source, ModifierKind::WeaponDamage)
    }

    /// Current and maximum health of a living entity with a vitality component.
    pub fn health(&self, entity: EntityId) -> Option<(i64, i64)> {
        let handle = self.registry.get(entity)?;
        let template = self.template_slot(handle)?;
        let max = self.rules.templates()[template.0 as usize].max_hp?;
        self.entities.health.get(handle.slot).map(|&hp| (hp, max))
    }

    pub(super) fn heal_candidate(&self, entity: SlotHandle, amount: i128) -> Option<i128> {
        let template = self.template_slot(entity)?;
        let max = self.rules.templates()[template.0 as usize].max_hp?;
        let old = *self.entities.health.get(entity.slot)?;
        (old > 0).then(|| amount.min(i128::from(max) - i128::from(old)))
    }

    pub(super) fn commit_heal(&mut self, target: SlotHandle, amount: i128) {
        if self.is_alive_slot(target)
            && let Some(&old) = self.entities.health.get(target.slot)
        {
            self.entities
                .health
                .insert(target.slot, (i128::from(old) + amount) as i64);
        }
    }

    pub(super) fn resolve_damage<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        let mut queue = std::mem::take(&mut self.damage.pending);
        let mut cursor = 0;
        while cursor < queue.len() {
            let hit = queue[cursor];
            cursor += 1;
            self.apply_hit::<TRACE>(hit, frame_derived, fused);
            queue.append(&mut self.damage.pending);
        }
        queue.clear();
        self.damage.pending = queue;
    }

    fn apply_hit<const TRACE: bool>(
        &mut self,
        hit: Hit,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        let mut chain = ChainProgress {
            token: hit.chain,
            status: hit
                .chain
                .map_or_else(ChainStatus::default, |id| self.damage.chains[id]),
        };
        let Some(template) = self.template_slot(hit.target) else {
            return;
        };
        let entity = &self.rules.templates()[template.0 as usize];
        let Some(max_hp) = entity.max_hp else {
            return;
        };
        if hit.damage < 0 {
            let amount = -i128::from(hit.damage);
            if let Some(healing) = self.heal_candidate(hit.target, amount).filter(|&v| v > 0) {
                self.commit_heal(hit.target, healing);
            }
            return;
        }
        let factor = self.rules.armor_factor(hit.warhead, entity.armor);
        let firepower = hit.firepower.unwrap_or_else(|| {
            hit.source
                .filter(|&source| self.is_alive_slot(source))
                .map_or(1 << 32, |source| self.weapon_damage_factor(source))
        });
        let powered = scale_damage(scale_damage(hit.damage, firepower), hit.elevation);
        if powered == 0 {
            return;
        }
        self.damage.raw = powered;
        self.damage.absorbed = 0;
        self.damage.remaining = powered;
        self.damage.warhead = hit.warhead;
        self.damage.prevent_death = false;
        self.damage_event::<TRACE>(hit, Phase::PreArmor, frame_derived, fused, &mut chain);
        if !self.is_alive_slot(hit.target) {
            return;
        }
        let damage_taken = self.combined_modifier(hit.target, ModifierKind::DamageTaken);
        let armored = scale_damage(self.damage.remaining, factor);
        let pending = scale_damage(armored, damage_taken);
        if pending == 0 {
            return;
        }
        self.damage.remaining = pending;
        self.damage_event::<TRACE>(hit, Phase::PreTake, frame_derived, fused, &mut chain);
        if !self.is_alive_slot(hit.target) {
            return;
        }
        let Some(&before_fatal_hook) = self.entities.health.get(hit.target.slot) else {
            return;
        };
        if self.damage.remaining >= before_fatal_hook {
            self.damage_event::<TRACE>(hit, Phase::PreFatal, frame_derived, fused, &mut chain);
            if !self.is_alive_slot(hit.target) {
                return;
            }
        }
        let Some(&old) = self.entities.health.get(hit.target.slot) else {
            return;
        };
        let minimum = i128::from(self.damage.prevent_death);
        let next = (i128::from(old) - i128::from(self.damage.remaining))
            .clamp(minimum, i128::from(max_hp)) as i64;
        if next != old {
            self.entities.health.insert(hit.target.slot, next);
            self.damage.remaining = old.saturating_sub(next);
            if old > next {
                self.presentation_damage_applied(hit.target, hit.warhead.filter(|_| next == 0));
            }
            self.damage_event::<TRACE>(hit, Phase::PostTake, frame_derived, fused, &mut chain);
            if old > next
                && hit.source.is_some_and(|source| {
                    source != hit.target && self.has_post_deal_response(source)
                })
            {
                self.damage_event::<TRACE>(hit, Phase::PostDeal, frame_derived, fused, &mut chain);
            }
            if old > next
                && next > 0
                && let Some(source) = hit.source
            {
                self.retaliate_after_damage(hit.target, source);
            }
        }
        if next == 0 {
            if self.is_alive_slot(hit.target) {
                self.damage_event::<TRACE>(hit, Phase::Death, frame_derived, fused, &mut chain);
                if self.is_alive_slot(hit.target) {
                    self.destroy_entity_with_refund::<TRACE>(hit.target, true);
                }
            }
            self.finish_presentation_hit();
        }
    }

    fn damage_event<const TRACE: bool>(
        &mut self,
        hit: Hit,
        phase: Phase,
        frame_derived: &mut usize,
        fused: &mut bool,
        chain: &mut ChainProgress,
    ) {
        if *fused || chain.status.stopped {
            return;
        }
        self.damage.context_active = true;
        self.drain_chain::<TRACE>(
            Event {
                bucket: Some(Bucket::Damage(phase)),
                subject: SlotTarget::Entity(if phase == Phase::PostDeal {
                    hit.source.expect("post-deal requires a live source")
                } else {
                    hit.target
                }),
                source: hit.source,
                caster_house: hit.caster_house,
                target: Some(hit.target),
                target_cell: None,
                depth: hit.depth,
                sequence_parent: hit.sequence_parent,
            },
            &[],
            frame_derived,
            fused,
            chain,
        );
        self.damage.context_active = false;
    }
}
