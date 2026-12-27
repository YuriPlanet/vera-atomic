// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derived per-house tag counts, maintained on entity tag and lifetime changes.

use super::{HouseId, Sim, TagId};
use crate::events::{Bucket, Event};
use engine_schema::{EventKind, HouseTagEdge, Rules};

const PAGE_SIZE: usize = 256;
type CountPage = Box<[u32; PAGE_SIZE]>;

/// Pages are allocated only when that house uses a tag in the page.
#[derive(Default)]
struct HouseTagPages(Vec<Option<CountPage>>);
#[derive(Clone, Copy, Default)]
struct WatchState {
    /// Count at the first effective change, rebased on any earlier delivery.
    before: Option<u32>,
    pending_from: u32,
    pending: bool,
    prev: Option<usize>,
    next: Option<usize>,
}

pub(crate) struct HouseTags {
    houses: Vec<HouseTagPages>,
    watched: Vec<TagId>,
    any_change: Vec<bool>,
    states: Vec<WatchState>,
    dirty: Vec<usize>,
    first: Option<usize>,
    last: Option<usize>,
}

impl HouseTags {
    pub(crate) fn new(houses: usize) -> Self {
        Self {
            houses: (0..houses).map(|_| HouseTagPages::default()).collect(),
            watched: Vec::new(),
            any_change: Vec::new(),
            states: Vec::new(),
            dirty: Vec::new(),
            first: None,
            last: None,
        }
    }

    /// Called once during initialization, after event capability validation.
    pub(crate) fn watch_rules(&mut self, rules: &Rules) {
        self.watched = rules
            .rules()
            .iter()
            .filter_map(|rule| match rule.event {
                EventKind::HouseTagChanged(tag, _) if rule.global => Some(tag),
                _ => None,
            })
            .collect();
        self.watched.sort_unstable();
        self.watched.dedup();
        self.any_change = vec![false; self.watched.len()];
        for rule in rules.rules() {
            if rule.global
                && let EventKind::HouseTagChanged(tag, HouseTagEdge::Any) = rule.event
            {
                self.any_change[self.watched.binary_search(&tag).expect("subscribed tag")] = true;
            }
        }
        self.states = vec![WatchState::default(); self.houses.len() * self.watched.len()];
    }

    pub(crate) fn change(&mut self, house: HouseId, tag: TagId, present: bool) {
        if !self.watched.is_empty()
            && let Ok(index) = self.watched.binary_search(&tag)
        {
            let key = house.0 as usize * self.watched.len() + index;
            if self.states[key].before.is_none() {
                self.states[key].before = Some(self.count(house, tag));
                self.dirty.push(key);
            }
        }
        let pages = &mut self.houses[house.0 as usize].0;
        let index = tag.0 as usize;
        let page_index = index / PAGE_SIZE;
        if present {
            if pages.len() <= page_index {
                pages.resize_with(page_index + 1, || None);
            }
            let page = pages[page_index].get_or_insert_with(|| Box::new([0; PAGE_SIZE]));
            page[index % PAGE_SIZE] += 1;
        } else {
            let count = pages
                .get_mut(page_index)
                .and_then(Option::as_mut)
                .map(|page| &mut page[index % PAGE_SIZE]);
            if let Some(count) = count
                && *count > 0
            {
                *count -= 1;
            } else {
                debug_assert!(false, "missing house tag count");
            }
        }
    }

    fn contains(&self, house: HouseId, tag: TagId) -> bool {
        self.count(house, tag) > 0
    }

    pub(crate) fn count(&self, house: HouseId, tag: TagId) -> u32 {
        let index = tag.0 as usize;
        self.houses
            .get(house.0 as usize)
            .and_then(|pages| pages.0.get(index / PAGE_SIZE))
            .and_then(Option::as_ref)
            .map_or(0, |page| page[index % PAGE_SIZE])
    }

    /// Count an effective tag across all houses, including scene entities.
    pub(crate) fn total(&self, tag: TagId) -> u32 {
        let index = tag.0 as usize;
        self.houses
            .iter()
            .filter_map(|pages| {
                pages
                    .0
                    .get(index / PAGE_SIZE)
                    .and_then(Option::as_ref)
                    .map(|page| page[index % PAGE_SIZE])
            })
            .sum()
    }

    fn key_parts(&self, key: usize) -> (HouseId, TagId) {
        (
            HouseId((key / self.watched.len()) as u32),
            self.watched[key % self.watched.len()],
        )
    }

    fn unlink(&mut self, key: usize) {
        let state = self.states[key];
        if !state.pending {
            return;
        }
        if let Some(prev) = state.prev {
            self.states[prev].next = state.next;
        } else {
            self.first = state.next;
        }
        if let Some(next) = state.next {
            self.states[next].prev = state.prev;
        } else {
            self.last = state.prev;
        }
        self.states[key].pending = false;
        self.states[key].prev = None;
        self.states[key].next = None;
    }

    fn enqueue(&mut self, key: usize, before: u32) {
        if self.states[key].pending {
            return;
        }
        self.states[key].pending_from = before;
        self.states[key].pending = true;
        self.states[key].prev = self.last;
        if let Some(last) = self.last {
            self.states[last].next = Some(key);
        } else {
            self.first = Some(key);
        }
        self.last = Some(key);
    }

    /// Frame barrier: one transition per subscribed pair, in first-change order.
    fn finish_frame(&mut self) {
        let mut dirty = std::mem::take(&mut self.dirty);
        for key in dirty.drain(..) {
            let before = self.states[key].before.take().expect("dirty watch");
            let (house, tag) = self.key_parts(key);
            let from = if self.states[key].pending {
                self.states[key].pending_from
            } else {
                before
            };
            let after = self.count(house, tag);
            if self.interested(key, from, after) {
                self.enqueue(key, from);
            } else {
                self.unlink(key);
            }
        }
        self.dirty = dirty;
    }

    fn interested(&self, key: usize, before: u32, after: u32) -> bool {
        before != after && (after == 0 || self.any_change[key % self.watched.len()])
    }

    pub(crate) fn hash_pending(&self, hash: &mut crate::hash::Fnv) {
        hash.u64(self.dirty.len() as u64);
        for &key in &self.dirty {
            let (house, tag) = self.key_parts(key);
            hash.u32(house.0);
            hash.u32(tag.0);
            hash.u32(self.states[key].before.expect("dirty watch"));
        }
        let mut count = 0u64;
        let mut cursor = self.first;
        while let Some(key) = cursor {
            count += 1;
            cursor = self.states[key].next;
        }
        hash.u64(count);
        cursor = self.first;
        while let Some(key) = cursor {
            let (house, tag) = self.key_parts(key);
            hash.u32(house.0);
            hash.u32(tag.0);
            hash.u32(self.states[key].pending_from);
            cursor = self.states[key].next;
        }
    }
}

impl Sim {
    pub(crate) fn house_has_tagged_entity(&self, house: HouseId, tag: TagId) -> bool {
        self.house_tags.contains(house, tag)
    }

    /// Processes at most the remaining frame-derived budget; pending pairs are
    /// retained until delivered or their original count is restored.
    pub(crate) fn settle_house_tag_changes<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        if self.house_tags.watched.is_empty() {
            return;
        }
        self.house_tags.finish_frame();
        // Leave room for the admitted root and its entire bounded event chain.
        // This avoids consuming a pending notification only to hit the frame
        // budget inside its first bucket; it can instead retry next frame.
        while !*fused
            && crate::MAX_FRAME_DERIVED_EVENTS.saturating_sub(*derived) > crate::MAX_DERIVED_EVENTS
        {
            let Some(key) = self.house_tags.first else {
                break;
            };
            let (house, tag) = self.house_tags.key_parts(key);
            let before = self.house_tags.states[key].pending_from;
            self.house_tags.unlink(key);
            // Earlier subscribers may have changed this same pair after the
            // barrier. Fold the change into this delivery, never the next two.
            let after = self.house_tags.count(house, tag);
            if let Some(dirty) = self.house_tags.states[key].before.as_mut() {
                *dirty = after;
            }
            if !self.house_tags.interested(key, before, after) {
                continue;
            }
            let edge = if after == 0 {
                HouseTagEdge::Lost
            } else {
                HouseTagEdge::Any
            };
            let delta = after as i32 - before as i32;
            *derived += 1;
            self.drain_immediate::<TRACE>(
                Event {
                    bucket: Some(Bucket::HouseTagChanged(tag, edge, delta)),
                    subject: super::SlotTarget::House(house),
                    source: None,
                    caster_house: None,
                    target: None,
                    target_cell: None,
                    target_surface: None,
                    depth: 0,
                    sequence_parent: None,
                },
                derived,
                fused,
            );
            self.drain_operation_counters::<TRACE>(derived, fused);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Position, ScopeTarget};
    use engine_math::SimFixed;
    use engine_schema::{TemplateId, compile_ini};

    #[test]
    fn unwatched_tags_have_no_notification_allocation() {
        let mut tags = HouseTags::new(2);
        let compiled = compile_ini("no-watches.ini", "[Tag:T]\n").unwrap();
        tags.watch_rules(&compiled.rules);
        tags.change(HouseId(0), compiled.symbols.tag("T").unwrap(), true);
        tags.finish_frame();
        assert!(tags.watched.is_empty() && tags.states.is_empty() && tags.dirty.is_empty());
        assert_eq!(tags.dirty.capacity(), 0);
        assert!(tags.first.is_none());
    }

    #[test]
    fn pending_losses_keep_fifo_order_and_cancel_only_if_restored_at_barrier() {
        let compiled = compile_ini(
            "watches.ini",
            "[Tag:A]\n[Tag:B]\n\
[Event:WatchA]\nGlobal=yes\nEvent=OnHouseTagChanged(A,Lost)\n\
[Event:WatchB]\nGlobal=yes\nEvent=OnHouseTagChanged(B,Lost)\n",
        )
        .unwrap();
        let a = compiled.symbols.tag("A").unwrap();
        let b = compiled.symbols.tag("B").unwrap();
        let mut tags = HouseTags::new(1);
        tags.watch_rules(&compiled.rules);
        tags.change(HouseId(0), a, true);
        tags.change(HouseId(0), b, true);
        tags.finish_frame();
        tags.change(HouseId(0), b, false);
        tags.change(HouseId(0), a, false);
        tags.finish_frame();
        let first = tags.first.unwrap();
        assert_eq!(tags.key_parts(first), (HouseId(0), b));
        assert_eq!(
            tags.key_parts(tags.states[first].next.unwrap()),
            (HouseId(0), a)
        );
        // Transient restoration within one frame cannot erase an earlier loss.
        tags.change(HouseId(0), b, true);
        tags.change(HouseId(0), b, false);
        tags.finish_frame();
        assert_eq!(tags.key_parts(tags.first.unwrap()), (HouseId(0), b));
        tags.change(HouseId(0), b, true);
        tags.finish_frame();
        assert_eq!(tags.key_parts(tags.first.unwrap()), (HouseId(0), a));
        assert_eq!(tags.first, tags.last);
    }

    #[test]
    fn budget_deferred_notification_is_cancelled_by_restoration() {
        let compiled = compile_ini(
            "watch-budget.ini",
            "[Tag:T]\n\
[Counter:Notices]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Event:Watch]\nGlobal=yes\nEvent=OnHouseTagChanged(T,Lost)\nEffect=Eff_AddCounter(OwnerHouse,Notices,1)\n",
        )
        .unwrap();
        let tag = compiled.symbols.tag("T").unwrap();
        let notices = compiled.symbols.counter("Notices").unwrap();
        let mut sim = Sim::new(compiled.rules, 1);
        sim.house_tags.change(HouseId(0), tag, true);
        sim.house_tags.finish_frame();
        let before_loss = sim.state_hash();
        sim.house_tags.change(HouseId(0), tag, false);
        let mut used = crate::MAX_FRAME_DERIVED_EVENTS;
        let mut fused = false;
        sim.settle_house_tag_changes::<false>(&mut used, &mut fused);
        assert!(sim.house_tags.first.is_some());
        assert_ne!(sim.state_hash(), before_loss);
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), notices),
            Some(0)
        );
        sim.house_tags.change(HouseId(0), tag, true);
        used = 0;
        sim.settle_house_tag_changes::<false>(&mut used, &mut fused);
        assert!(sim.house_tags.first.is_none());
        assert_eq!(sim.state_hash(), before_loss);
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), notices),
            Some(0)
        );
        sim.house_tags.change(HouseId(0), tag, false);
        sim.settle_house_tag_changes::<false>(&mut used, &mut fused);
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), notices),
            Some(1)
        );
        assert_eq!(used, 2); // Notification plus the counter-change event.
    }

    #[test]
    fn distant_tags_use_independent_lazily_allocated_pages() {
        let mut tags = HouseTags::new(2);
        let near = TagId(1);
        let far = TagId(1_000_003);
        tags.change(HouseId(0), far, true);
        tags.change(HouseId(0), far, true);
        tags.change(HouseId(1), near, true);
        assert!(tags.contains(HouseId(0), far));
        assert!(!tags.contains(HouseId(0), near));
        assert!(!tags.contains(HouseId(1), far));
        assert_eq!(
            tags.houses[0]
                .0
                .iter()
                .filter(|page| page.is_some())
                .count(),
            1
        );
        assert_eq!(
            tags.houses[1]
                .0
                .iter()
                .filter(|page| page.is_some())
                .count(),
            1
        );
        tags.change(HouseId(0), far, false);
        assert!(tags.contains(HouseId(0), far));
        tags.change(HouseId(0), far, false);
        assert!(!tags.contains(HouseId(0), far));
        assert!(tags.contains(HouseId(1), near));
    }

    #[test]
    fn counts_follow_tag_changes_destruction_and_slot_reuse_without_map() {
        let compiled = compile_ini(
            "tags.ini",
            "[Tag:Radar]\n[Entity:Station]\nTags=Radar\n[Entity:Other]\n",
        )
        .expect("rules");
        let tag = compiled.symbols.tag("Radar").expect("tag");
        let radar = compiled.symbols.template("Station").expect("template");
        let other = compiled.symbols.template("Other").expect("template");
        let mut sim = Sim::new(compiled.rules, 2);
        let pos = Position {
            x: SimFixed::from_bits(0),
            y: SimFixed::from_bits(0),
        };
        let spawn = |template: TemplateId, house| Command::Spawn {
            template,
            house,
            position: pos,
        };
        sim.step(&[
            spawn(radar, HouseId(0)),
            spawn(radar, HouseId(0)),
            spawn(radar, HouseId(1)),
        ])
        .unwrap();
        let entities: Vec<_> = sim.entities().collect();
        assert!(sim.house_has_tagged_entity(HouseId(0), tag));
        assert!(sim.house_has_tagged_entity(HouseId(1), tag));
        let first = sim.registry.get(entities[0]).unwrap();
        sim.set_entity_tag(first.slot, tag, false);
        assert!(sim.house_has_tagged_entity(HouseId(0), tag));
        sim.step(&[Command::Despawn {
            entity: entities[1],
        }])
        .unwrap();
        assert!(!sim.house_has_tagged_entity(HouseId(0), tag));
        assert!(sim.house_has_tagged_entity(HouseId(1), tag));
        sim.step(&[spawn(other, HouseId(0))]).unwrap();
        assert!(!sim.house_has_tagged_entity(HouseId(0), tag));
        assert!(!sim.has_tag(ScopeTarget::Entity(entities[1]), tag));
        sim.set_entity_tag(first.slot, tag, true);
        assert!(sim.house_has_tagged_entity(HouseId(0), tag));
        sim.step(&[Command::Despawn {
            entity: entities[0],
        }])
        .unwrap();
        assert!(!sim.house_has_tagged_entity(HouseId(0), tag));
    }
}
