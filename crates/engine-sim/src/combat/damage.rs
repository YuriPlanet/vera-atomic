// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Authoritative health and one ordered damage transaction at a time.

use super::events::{Bucket, Event};
use super::hash::Fnv;
use super::{EntityId, HouseId, Sim, SlotHandle, SlotTarget};
use engine_schema::{CounterId, ModifierKind, WarheadId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Phase {
    PreArmor,
    PreTake,
    PreFatal,
    PostTake,
    PostDeal,
    Death,
}

#[derive(Clone, Copy)]
pub(crate) struct Hit {
    pub(crate) source: Option<SlotHandle>,
    pub(crate) caster_house: Option<HouseId>,
    pub(crate) target: SlotHandle,
    pub(crate) damage: i64,
    pub(crate) firepower: Option<i64>,
    pub(crate) elevation: i64,
    pub(crate) warhead: Option<WarheadId>,
    pub(crate) depth: u8,
    pub(crate) chain: Option<usize>,
    // Wave-local scheduler scratch: drained within the step before state_hash.
    pub(crate) sequence_parent: Option<usize>,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct ChainStatus {
    pub(crate) derived: usize,
    pub(crate) stopped: bool,
}

#[derive(Default)]
pub(crate) struct ChainProgress {
    pub(crate) token: Option<usize>,
    pub(crate) status: ChainStatus,
}

impl ChainProgress {
    pub(crate) fn token(&mut self, damage: &mut Damage) -> usize {
        *self.token.get_or_insert_with(|| {
            let token = damage.chains.len();
            damage.chains.push(self.status);
            token
        })
    }
}

struct Impact {
    house: HouseId,
    victim: EntityId,
    source: Option<EntityId>,
}

#[derive(Default)]
pub(crate) struct Damage {
    // Optional, one-frame projection. Never consumed by simulation or replay.
    impacts: Option<Vec<Impact>>,
    pub(crate) context_active: bool,
    pub(crate) pending: Vec<Hit>,
    pub(crate) chains: Vec<ChainStatus>,
    // Frame-local scratch for a root's suffix; always empty outside its barrier.
    pub(crate) root_hits: Vec<Hit>,
    pub(crate) raw: i64,
    pub(crate) absorbed: i64,
    pub(crate) remaining: i64,
    pub(crate) warhead: Option<WarheadId>,
    pub(crate) prevent_death: bool,
    // Ordered damage rules read earlier stages from this transaction overlay.
    pub(crate) stage_counters: Vec<((SlotTarget, CounterId), i64)>,
    // Reused only within a bucket commit.
    pub(crate) elevation_factors: Vec<i64>,
}

fn scale_damage(value: i64, factor: i64) -> i64 {
    let scaled = (i128::from(value) * i128::from(factor)) / (1i128 << 32);
    scaled.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

impl Sim {
    pub fn record_impacts(&mut self, enabled: bool) {
        self.damage.impacts = enabled.then(Vec::new);
    }

    /// Actual HP losses from an entity source this frame, for the victim's owner.
    /// A concealed or unidentified attacker stays anonymous. Environmental
    /// damage with no source never appears in this stream.
    pub fn observed_impacts(
        &self,
        house: HouseId,
    ) -> impl Iterator<Item = (EntityId, Option<EntityId>)> + '_ {
        self.damage
            .impacts
            .iter()
            .flatten()
            .filter(move |hit| hit.house == house)
            .map(|hit| (hit.victim, hit.source))
    }

    fn report_impact(&mut self, hit: Hit) {
        if self.damage.impacts.is_none() {
            return;
        }
        let (Some(house), Some(victim), Some(id)) = (
            self.owner_slot(hit.target),
            self.registry.id(hit.target),
            hit.source.and_then(|s| self.registry.id(s)),
        ) else {
            return;
        };
        let mut budget = crate::MAX_ENTITIES;
        let source = (self.owner(id) == Some(house)
            || self
                .visibility_access(house, id, &mut budget)
                .is_ok_and(|a| a.visible && a.identified))
        .then_some(id);
        if let Some(out) = &mut self.damage.impacts {
            out.push(Impact {
                house,
                victim,
                source,
            });
        }
    }
}

impl Damage {
    pub(crate) fn clear_impacts(&mut self) {
        if let Some(out) = &mut self.impacts {
            out.clear();
        }
    }

    pub(crate) fn stage_counter(&self, target: SlotTarget, id: CounterId) -> Option<i64> {
        let index = self
            .stage_counters
            .binary_search_by_key(&(target, id), |entry| entry.0)
            .ok()?;
        Some(self.stage_counters[index].1)
    }

    pub(crate) fn hash(&self, hash: &mut Fnv) {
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

    pub(crate) fn heal_candidate(&self, entity: SlotHandle, amount: i128) -> Option<i128> {
        let template = self.template_slot(entity)?;
        let max = self.rules.templates()[template.0 as usize].max_hp?;
        let old = *self.entities.health.get(entity.slot)?;
        (old > 0).then(|| amount.min(i128::from(max) - i128::from(old)))
    }

    pub(crate) fn commit_heal(
        &mut self,
        target: SlotHandle,
        amount: i128,
        source: Option<SlotHandle>,
        depth: u8,
        sequence_parent: Option<usize>,
    ) -> Option<Event> {
        let actual = i64::try_from(self.heal_candidate(target, amount)?)
            .ok()
            .filter(|&n| n > 0)?;
        let old = *self.entities.health.get(target.slot)?;
        self.entities.health.insert(target.slot, old + actual);
        let source = source.filter(|&h| self.is_alive_slot(h));
        Some(Event {
            bucket: Some(Bucket::PostHeal(actual)),
            subject: SlotTarget::Entity(target),
            source,
            caster_house: source.and_then(|h| self.owner_slot(h)),
            target: Some(target),
            target_cell: None,
            target_surface: None,
            depth,
            sequence_parent,
        })
    }
    pub(crate) fn resolve_damage<const TRACE: bool>(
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
        if self.on_exit_track(hit.target) {
            return;
        }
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
            if let Some(event) = self.commit_heal(
                hit.target,
                amount,
                hit.source,
                hit.depth,
                hit.sequence_parent,
            ) {
                self.drain_chain::<TRACE>(event, &[], frame_derived, fused, &mut chain);
                if let Some(id) = chain.token {
                    self.damage.chains[id] = chain.status;
                }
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
                self.report_impact(hit);
                self.presentation_damage_applied(hit, old, next, max_hp);
            }
            self.damage_event::<TRACE>(hit, Phase::PostTake, frame_derived, fused, &mut chain);
            if old > next {
                if next == 0 {
                    if let Some(recipient) = self.kill_recipient(hit.source, hit.target) {
                        self.damage_event_to::<TRACE>(
                            hit,
                            Phase::PostDeal,
                            (recipient, Some(hit.target)),
                            frame_derived,
                            fused,
                            &mut chain,
                        );
                    }
                } else if hit.source.is_some_and(|source| {
                    source != hit.target && self.has_post_deal_response(source)
                }) {
                    let source = hit.source.expect("live source checked");
                    self.damage_event_to::<TRACE>(
                        hit,
                        Phase::PostDeal,
                        (source, Some(hit.target)),
                        frame_derived,
                        fused,
                        &mut chain,
                    );
                }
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
                    self.attribute_escort_losses::<TRACE>(hit, frame_derived, fused, &mut chain);
                }
                if self.is_alive_slot(hit.target) {
                    self.destroy_entity_with_refund::<TRACE>(hit.target, true);
                }
            }
            self.finish_presentation_hit();
        }
    }

    /// Resolve promotion attribution without synthesising a second damage hit.
    /// A promotable open-topped direct carrier takes priority over its qualified
    /// shooter; an untrainable missile child then falls back to its live platform.
    fn kill_recipient(&self, source: Option<SlotHandle>, victim: SlotHandle) -> Option<SlotHandle> {
        let source = source?;
        if !self.is_alive_slot(source)
            || !self.is_alive_slot(victim)
            || source == victim
            || !self.kill_is_hostile(source, victim)
        {
            return None;
        }
        if let Some((host, _)) = self.fire_port(source)
            && self.qualified_recipient(host, victim)
        {
            return Some(host);
        }
        if self.qualified_recipient(source, victim) {
            return Some(source);
        }
        let platform = self
            .entities
            .vector_bodies
            .get(source.slot)
            .and_then(|body| body.launcher)
            .and_then(|launcher| launcher.source)
            .filter(|&platform| platform != source)
            .or_else(|| self.topology_host(source));
        let platform = platform.filter(|&platform| self.is_alive_slot(platform))?;
        if let Some((host, _)) = self.fire_port(platform)
            && self.qualified_recipient(host, victim)
        {
            return Some(host);
        }
        self.qualified_recipient(platform, victim)
            .then_some(platform)
    }

    fn qualified_recipient(&self, recipient: SlotHandle, victim: SlotHandle) -> bool {
        self.is_alive_slot(recipient)
            && recipient != victim
            && self.kill_is_hostile(recipient, victim)
            && self.has_post_deal_response(recipient)
    }

    fn kill_is_hostile(&self, recipient: SlotHandle, victim: SlotHandle) -> bool {
        let (Some(recipient_house), Some(victim_house)) =
            (self.owner_slot(recipient), self.owner_slot(victim))
        else {
            return false;
        };
        self.houses_are_allied(recipient_house, victim_house) == Some(false)
    }

    fn attribute_escort_losses<const TRACE: bool>(
        &mut self,
        hit: Hit,
        frame_derived: &mut usize,
        fused: &mut bool,
        chain: &mut ChainProgress,
    ) {
        // `Phase::Death` has already committed rescues. The remaining topology
        // subtree is exactly the set retirement will remove, in stable order.
        let lost: Vec<_> = self
            .topology_subtree(hit.target)
            .into_iter()
            .filter(|&victim| victim != hit.target && self.is_alive_slot(victim))
            .collect();
        for victim in lost {
            if !self.is_alive_slot(victim) || self.entities.health.get(victim.slot) == Some(&0) {
                continue;
            }
            let Some(recipient) = self.kill_recipient(hit.source, victim) else {
                continue;
            };
            if !self.kill_is_hostile(recipient, victim) {
                continue;
            }
            self.entities.health.insert(victim.slot, 0);
            self.damage_event_to::<TRACE>(
                hit,
                Phase::PostDeal,
                (recipient, Some(victim)),
                frame_derived,
                fused,
                chain,
            );
            if *fused || chain.status.stopped {
                return;
            }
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
        self.damage_event_to::<TRACE>(
            hit,
            phase,
            (hit.target, Some(hit.target)),
            frame_derived,
            fused,
            chain,
        );
    }

    fn damage_event_to<const TRACE: bool>(
        &mut self,
        hit: Hit,
        phase: Phase,
        (subject, target): (SlotHandle, Option<SlotHandle>),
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
                subject: SlotTarget::Entity(subject),
                source: hit.source,
                caster_house: hit.caster_house,
                target,
                target_cell: None,
                target_surface: None,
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
