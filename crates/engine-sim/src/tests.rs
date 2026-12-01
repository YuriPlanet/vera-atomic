use super::*;
use engine_schema::compile_ini;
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
    assert_eq!(sim.entity_components[0].tags.len(), 2);
    assert!(sim.entity_components[0].tags.contains(&tag.0));
    assert!(sim.entity_components[0].tags.contains(&label.0));
    assert_eq!(sim.entity_components[0].counters, [0]);
    sim.step(&[add(-2)]).unwrap();
    assert!(sim.entity_components[0].counters.is_empty());
    assert!(sim.entity_counters[0].as_ref().unwrap().get(0).is_none());
    sim.step(&[add(2), Command::Despawn { entity: e }]).unwrap();
    assert!(sim.entity_components[0].tags.is_empty());
    assert!(sim.entity_components[0].counters.is_empty());
    assert!(
        !sim.entity_tags[tag.0 as usize]
            .as_ref()
            .unwrap()
            .contains(0)
    );
    assert!(sim.entity_counters[0].as_ref().unwrap().get(0).is_none());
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
        sim.entity_components
            .iter()
            .map(|c| c.tags.len())
            .sum::<usize>(),
        20_020
    );
    assert_eq!(
        sim.entity_components
            .iter()
            .map(|c| c.counters.len())
            .sum::<usize>(),
        20
    );
    assert_eq!(sim.entity_counters[0].as_ref().unwrap().values.len(), 20);
    let before = sim.state_hash();
    assert_eq!(before, sim.state_hash());
    let removals: Vec<_> = entities
        .iter()
        .step_by(1000)
        .map(|&entity| Command::Despawn { entity })
        .collect();
    sim.step(&removals).unwrap();
    assert!(sim.entity_counters[0].as_ref().unwrap().values.is_empty());
    assert!(sim.entity_components.iter().all(|c| c.counters.is_empty()));
}
