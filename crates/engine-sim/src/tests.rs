// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::storage::{DenseSparseSet, PagedBitSet};
use engine_schema::compile_ini;

#[test]
fn external_registry_reuse_is_independent_of_storage_reuse() {
    let rules = compile_ini("identity.ini", "[Entity:Drone]\n")
        .unwrap()
        .rules;
    let mut sim = Sim::new(rules, 1);
    let spawn = Command::Spawn {
        template: TemplateId(0),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(0),
            y: SimFixed::from_bits(0),
        },
    };
    sim.step(&[spawn.clone(), spawn.clone()]).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[
        Command::Despawn { entity: ids[0] },
        Command::Despawn { entity: ids[1] },
    ])
    .unwrap();
    sim.step(&[spawn]).unwrap();
    let new_id = sim.entities().next().unwrap();
    let internal = sim.registry.get(new_id).unwrap();
    assert_eq!(internal.slot, 1);
    assert_eq!(
        new_id,
        EntityId::from_wire((1u64 << 32) | (ids[0].to_wire() as u32 as u64)).unwrap()
    );
    assert!(!sim.is_alive(ids[0]));
    assert!(!sim.is_alive(ids[1]));
    assert!(sim.is_alive(new_id));
}

#[test]
fn entity_store_keeps_parallel_slots_aligned_and_retires_exhausted_generation() {
    let mut store = EntityStore::new(1, 1);
    let position = Position {
        x: SimFixed::from_bits(0),
        y: SimFixed::from_bits(0),
    };
    let pose = SpatialPose {
        position,
        z: SimFixed::from_bits(0),
        layer: Layer::Ground,
        surface_id: 0,
    };
    let first = store.allocate(TemplateId(0), HouseId(0), pose).unwrap();
    store.generations[first.slot as usize] = u32::MAX;
    store.despawn(SlotHandle {
        slot: first.slot,
        generation: u32::MAX,
    });
    let next = store.allocate(TemplateId(0), HouseId(0), pose).unwrap();
    assert_eq!(next.slot, 1);
    assert_eq!(next.generation, 0);
    let length = store.live.len();
    assert_eq!(store.generations.len(), length);
    assert_eq!(store.positions.len(), length);
    assert_eq!(store.heights.len(), length);
    assert_eq!(store.layers.len(), length);
    assert_eq!(store.surfaces.len(), length);
    assert_eq!(store.owners.len(), length);
    assert_eq!(store.templates.len(), length);
    assert_eq!(store.entity_components.len(), length);
}
#[test]
fn sparse_pages_allocate_only_when_touched_and_swap_removal_updates_indices() {
    let mut set = DenseSparseSet::default();
    set.insert(900_000, 7);
    set.insert(900_001, 8);
    assert_eq!(set.sparse.iter().filter(|p| p.is_some()).count(), 1);
    assert_eq!(set.get(2), None);
    set.remove(900_000);
    assert_eq!(set.get(900_001), Some(&8));
    set.remove(900_001);
    assert_eq!(set.get(900_001), None);
}
#[test]
fn tag_pages_are_allocated_and_released_only_for_present_members() {
    let mut tags = PagedBitSet::default();
    tags.set(900_000, true);
    tags.set(900_001, true);
    assert_eq!(tags.0.iter().filter(|page| page.is_some()).count(), 1);
    tags.set(900_000, false);
    assert!(tags.contains(900_001));
    tags.set(900_001, false);
    assert!(tags.0.iter().all(Option::is_none));
}

#[test]
fn storage_tracks_only_attached_and_nondefault_components() {
    let ini = "[Tag:T]\n[Counter:E]\nScope=Entity\nMin=0\nMax=10\nInitial=1\n[Counter:H]\nScope=House\nMin=0\nMax=10\nInitial=2\n[Entity:Drone]\nTags=T\n";
    let compiled = compile_ini("test.ini", ini).unwrap();
    let tag = compiled.symbols.tag("T").unwrap();
    let label = compiled.symbols.tag("Drone").unwrap();
    let mut sim = Sim::new(compiled.rules, 3);
    assert!(sim.houses.iter().all(|h| h.counters == [2]));
    assert_eq!(sim.house_counter_index, [None, Some(0)]);
    let position = Position {
        x: SimFixed::from_int(0),
        y: SimFixed::from_int(0),
    };
    sim.step(&[Command::Spawn {
        template: TemplateId(0),
        house: HouseId(0),
        position,
    }])
    .unwrap();
    let e = sim.entities().next().unwrap();
    let add = |delta| Command::AddCounter {
        target: ScopeTarget::Entity(e),
        counter: CounterId(0),
        delta,
    };
    sim.step(&[add(2)]).unwrap();
    assert_eq!(sim.entities.entity_components[0].tags.len(), 2);
    assert!(sim.entities.entity_components[0].tags.contains(&tag.0));
    assert!(sim.entities.entity_components[0].tags.contains(&label.0));
    assert_eq!(sim.entities.entity_components[0].counters, [0]);
    sim.step(&[add(-2)]).unwrap();
    assert!(sim.entities.entity_components[0].counters.is_empty());
    assert!(
        sim.entities.entity_counters[0]
            .as_ref()
            .unwrap()
            .get(0)
            .is_none()
    );
    sim.step(&[add(2), Command::Despawn { entity: e }]).unwrap();
    assert!(sim.entities.entity_components[0].tags.is_empty());
    assert!(sim.entities.entity_components[0].counters.is_empty());
    assert!(
        !sim.entities.entity_tags[tag.0 as usize]
            .as_ref()
            .unwrap()
            .contains(0)
    );
    assert!(
        sim.entities.entity_counters[0]
            .as_ref()
            .unwrap()
            .get(0)
            .is_none()
    );
}

#[test]
fn twenty_thousand_entities_keep_sparse_memberships() {
    let ini = "[Tag:T]\n[Counter:E]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n[Entity:Empty]\nTags=\n[Entity:Tagged]\nTags=T\n";
    let mut sim = Sim::new(compile_ini("test.ini", ini).unwrap().rules, 1);
    let position = Position {
        x: SimFixed::from_int(0),
        y: SimFixed::from_int(0),
    };
    let commands: Vec<_> = (0..20_000)
        .map(|i| Command::Spawn {
            template: TemplateId(u32::from(i % 1000 == 0)),
            house: HouseId(0),
            position,
        })
        .collect();
    sim.step(&commands).unwrap();
    let entities: Vec<_> = sim.entities().collect();
    let changes: Vec<_> = entities
        .iter()
        .step_by(1000)
        .map(|&entity| Command::AddCounter {
            target: ScopeTarget::Entity(entity),
            counter: CounterId(0),
            delta: 1,
        })
        .collect();
    sim.step(&changes).unwrap();
    assert_eq!(
        sim.entities
            .entity_components
            .iter()
            .map(|c| c.tags.len())
            .sum::<usize>(),
        20_020
    );
    assert_eq!(
        sim.entities
            .entity_components
            .iter()
            .map(|c| c.counters.len())
            .sum::<usize>(),
        20
    );
    assert_eq!(
        sim.entities.entity_counters[0]
            .as_ref()
            .unwrap()
            .values
            .len(),
        20
    );
    let before = sim.state_hash();
    assert_eq!(before, sim.state_hash());
    let removals: Vec<_> = entities
        .iter()
        .step_by(1000)
        .map(|&entity| Command::Despawn { entity })
        .collect();
    sim.step(&removals).unwrap();
    assert!(
        sim.entities.entity_counters[0]
            .as_ref()
            .unwrap()
            .values
            .is_empty()
    );
    assert!(
        sim.entities
            .entity_components
            .iter()
            .all(|c| c.counters.is_empty())
    );
}
