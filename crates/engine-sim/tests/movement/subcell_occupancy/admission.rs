// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_sim::{Command, HouseId};

use super::common::{cell, center, setup, spawn};

#[test]
fn same_frame_spawns_fill_distinct_slots_without_moving_existing_members() {
    let (mut sim, symbols) = setup(false);
    let at = cell(6, 5);
    let template = symbols.template("Five").unwrap();
    let commands = vec![
        Command::Spawn {
            template,
            house: HouseId(0),
            position: center(at)
        };
        5
    ];
    sim.step(&commands).unwrap();
    let entities: Vec<_> = sim.entities().collect();
    assert_eq!(entities.len(), 5);
    let mut slots = Vec::new();
    for entity in entities {
        let (current, slot, _) = sim.ground_subcell(entity).unwrap();
        assert_eq!(current, at);
        assert!(!slots.contains(&slot));
        slots.push(slot);
    }
    slots.sort_unstable();
    assert_eq!(slots, vec![0, 1, 2, 3, 4]);
}

#[test]
fn layouts_have_one_three_or_five_slots_and_entity_overrides_locomotor() {
    for (name, capacity) in [
        ("Single", 1),
        ("Three", 3),
        ("Five", 5),
        ("ThreeByEntity", 3),
        ("FiveByEntity", 5),
        ("OneByEntity", 1),
    ] {
        let (mut sim, symbols) = setup(false);
        let target = cell(6, 5);
        let center = center(target);
        let quarter = 1_i64 << 30;
        let triangle_height = 619_925_131_i64;
        let mut slots = Vec::new();
        let mut positions = Vec::new();
        for _ in 0..capacity {
            let id = spawn(&mut sim, &symbols, name, 0, target).expect(name);
            let (at, slot, _) = sim.ground_subcell(id).expect("ground slot");
            assert_eq!(at, target);
            assert!(!slots.contains(&slot), "{name}: repeated slot");
            slots.push(slot);
            let position = sim.position(id).unwrap();
            let xy = (position.x.to_bits(), position.y.to_bits());
            assert!(!positions.contains(&xy));
            positions.push(xy);
            let offset = match (capacity, slot) {
                (1, 0) | (5, 0) => (0, 0),
                (3, 0) => (-quarter, -triangle_height),
                (3, 1) => (quarter, -triangle_height),
                (3, 2) => (0, 2 * triangle_height),
                (5, 1) => (-quarter, -quarter),
                (5, 2) => (quarter, -quarter),
                (5, 3) => (-quarter, quarter),
                (5, 4) => (quarter, quarter),
                _ => panic!("{name}: invalid slot {slot}"),
            };
            assert_eq!(
                (position.x.to_bits(), position.y.to_bits()),
                (center.x.to_bits() + offset.0, center.y.to_bits() + offset.1),
                "{name}: incorrect slot geometry"
            );
        }
        slots.sort_unstable();
        assert_eq!(slots, (0..capacity).collect::<Vec<_>>());
        assert!(
            spawn(&mut sim, &symbols, name, 0, target).is_none(),
            "{name}: exceeded capacity"
        );
    }
}

#[test]
fn sharing_requires_same_house_and_same_resolved_layout() {
    for (first, next, house, allowed) in [
        ("Five", "FiveByEntity", 0, true),
        ("Three", "ThreeByEntity", 0, true),
        ("Five", "Three", 0, false),
        ("Three", "FiveByEntity", 0, false),
        ("Five", "Five", 1, false), // allied, different House
        ("Five", "Five", 2, false), // enemy House
    ] {
        let (mut sim, symbols) = setup(false);
        let at = cell(6, 5);
        let a = spawn(&mut sim, &symbols, first, 0, at).unwrap();
        let b = spawn(&mut sim, &symbols, next, house, at);
        assert_eq!(b.is_some(), allowed, "{first} / {next} / {house}");
        assert_eq!(sim.ground_subcell(a).unwrap().0, at);
        assert_eq!(sim.owner(a), Some(HouseId(0)));
        if let Some(b) = b {
            assert_ne!(
                sim.ground_subcell(a).unwrap().1,
                sim.ground_subcell(b).unwrap().1
            );
        }
    }
}

#[test]
fn retiring_a_middle_occupant_preserves_slots_zero_and_one_and_reuses_generation() {
    let (mut sim, symbols) = setup(false);
    let at = cell(6, 5);
    let mut group = Vec::new();
    for _ in 0..5 {
        group.push(spawn(&mut sim, &symbols, "Five", 0, at).unwrap());
    }
    let first = sim.ground_subcell(group[0]).unwrap();
    let second = sim.ground_subcell(group[1]).unwrap();
    assert_eq!((first.1, second.1), (0, 1));
    let retired = group[2];
    let released_slot = sim.ground_subcell(retired).unwrap().1;
    sim.step(&[Command::Despawn { entity: retired }]).unwrap();
    assert!(!sim.is_alive(retired));
    assert_eq!(sim.ground_subcell(group[0]), Some(first));
    assert_eq!(sim.ground_subcell(group[1]), Some(second));
    let replacement = spawn(&mut sim, &symbols, "Five", 0, at).unwrap();
    assert_ne!(replacement, retired);
    assert_eq!(replacement.to_wire() as u32, retired.to_wire() as u32);
    assert_eq!(sim.ground_subcell(replacement).unwrap().1, released_slot);
    assert_eq!(sim.ground_subcell(group[0]), Some(first));
    assert_eq!(sim.ground_subcell(group[1]), Some(second));
}
