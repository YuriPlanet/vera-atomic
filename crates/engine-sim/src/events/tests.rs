// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn validates_stored_speed_boundaries() {
    for value in [
        None,
        Some(0),
        Some(-1),
        Some(i64::MIN),
        Some((1i64 << 32) + 1),
    ] {
        assert!(!valid_speed(value));
    }
    assert!(valid_speed(Some(1)));
    assert!(valid_speed(Some(1i64 << 32)));
}

#[test]
fn event_bindings_are_explicit_and_generation_checked() {
    let compiled = engine_schema::compile_ini("binding.ini", "[Entity:Drone]\n").unwrap();
    let template = compiled.symbols.template("Drone").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    let spawn = || Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_int(0),
            y: SimFixed::from_int(0),
        },
    };
    sim.step(&[spawn(), spawn()]).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[1]).unwrap();
    let event = Event {
        bucket: Some(Bucket::Spawn),
        subject: SlotTarget::Entity(target),
        source: Some(source),
        target: Some(target),
        depth: 0,
    };
    assert_eq!(
        sim.actor_target(event, ActorSelector::Source),
        Some(SlotTarget::Entity(source))
    );
    assert_eq!(
        sim.actor_target(event, ActorSelector::Target),
        Some(SlotTarget::Entity(target))
    );
    let counter = Event::counter(SlotTarget::Entity(target), CounterId(0), 1);
    assert_eq!(sim.actor_target(counter, ActorSelector::Source), None);
    assert_eq!(sim.actor_target(counter, ActorSelector::Target), None);
    sim.step(&[Command::Despawn { entity: ids[0] }, spawn()])
        .unwrap();
    assert_eq!(sim.actor_target(event, ActorSelector::Source), None);
    assert_eq!(
        sim.actor_target(
            Event {
                subject: SlotTarget::Entity(source),
                ..event
            },
            ActorSelector::Self_
        ),
        None
    );
    assert_eq!(
        sim.actor_target(event, ActorSelector::Target),
        Some(SlotTarget::Entity(target))
    );
}
