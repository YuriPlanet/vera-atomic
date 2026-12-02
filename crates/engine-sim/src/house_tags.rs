// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derived per-house tag counts, maintained on entity tag and lifetime changes.

use super::{HouseId, Sim, TagId};

const PAGE_SIZE: usize = 256;
type CountPage = Box<[u32; PAGE_SIZE]>;

/// Pages are allocated only when that house uses a tag in the page.
#[derive(Default)]
struct HouseTagPages(Vec<Option<CountPage>>);
pub(super) struct HouseTags(Vec<HouseTagPages>);

impl HouseTags {
    pub(super) fn new(houses: usize) -> Self {
        Self((0..houses).map(|_| HouseTagPages::default()).collect())
    }

    pub(super) fn change(&mut self, house: HouseId, tag: TagId, present: bool) {
        let pages = &mut self.0[house.0 as usize].0;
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
        let index = tag.0 as usize;
        self.0
            .get(house.0 as usize)
            .and_then(|pages| pages.0.get(index / PAGE_SIZE))
            .and_then(Option::as_ref)
            .is_some_and(|page| page[index % PAGE_SIZE] > 0)
    }
}

impl Sim {
    pub(super) fn house_has_tagged_entity(&self, house: HouseId, tag: TagId) -> bool {
        self.house_tags.contains(house, tag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Position, ScopeTarget};
    use engine_math::SimFixed;
    use engine_schema::{TemplateId, compile_ini};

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
        assert_eq!(tags.0[0].0.iter().filter(|page| page.is_some()).count(), 1);
        assert_eq!(tags.0[1].0.iter().filter(|page| page.is_some()).count(), 1);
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
