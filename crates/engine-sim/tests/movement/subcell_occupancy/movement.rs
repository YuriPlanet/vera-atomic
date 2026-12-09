// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_sim::{Command, EntityId};

use super::common::{cell, order, setup, setup_contact, spawn};

fn positions_are_unique(sim: &engine_sim::Sim, group: &[EntityId]) {
    let mut occupied = Vec::new();
    for &id in group {
        if let Some((at, slot, _)) = sim.ground_subcell(id) {
            let entry = (at.x, at.y, slot);
            assert!(!occupied.contains(&entry), "two units share a subcell");
            occupied.push(entry);
        }
    }
}

#[test]
fn five_unit_formation_really_converges_on_one_cell_with_distinct_world_positions() {
    let (mut sim, symbols) = setup(false);
    let mut units = Vec::new();
    for y in 3..8 {
        units.push(spawn(&mut sim, &symbols, "Five", 0, cell(3, y)).unwrap());
    }
    let goal = cell(12, 5);
    order(&mut sim, &units, goal);
    for _ in 0..1000 {
        positions_are_unique(&sim, &units);
        if units
            .iter()
            .all(|&id| sim.movement_status(id).is_some_and(|s| s.arrivals > 0))
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let mut slots = Vec::new();
    let mut xy = Vec::new();
    for id in units {
        let (at, slot, _) = sim.ground_subcell(id).unwrap();
        assert_eq!(at, goal);
        assert!(!slots.contains(&slot));
        slots.push(slot);
        let p = sim.position(id).unwrap();
        let position = (p.x.to_bits(), p.y.to_bits());
        assert!(!xy.contains(&position));
        xy.push(position);
        assert_eq!(sim.movement_status(id).unwrap().arrivals, 1);
    }
    slots.sort_unstable();
    assert_eq!(slots, vec![0, 1, 2, 3, 4]);
}

fn full_cell_run() -> (Vec<u64>, engine_map::CellCoord) {
    let (mut sim, symbols) = setup(false);
    let full = cell(10, 5);
    let mut occupied = Vec::new();
    for _ in 0..5 {
        occupied.push(spawn(&mut sim, &symbols, "Five", 0, full).unwrap());
    }
    let incoming = spawn(&mut sim, &symbols, "Five", 0, cell(2, 5)).unwrap();
    order(&mut sim, &[incoming], full);
    let mut hashes = vec![sim.state_hash()];
    for _ in 0..1000 {
        positions_are_unique(&sim, &occupied);
        if sim
            .movement_status(incoming)
            .is_some_and(|status| status.arrivals > 0)
        {
            break;
        }
        sim.step(&[]).unwrap();
        hashes.push(sim.state_hash());
    }
    let actual = sim.position(incoming).unwrap().cell_floor();
    assert_ne!(actual, full, "a sixth unit entered the full cell");
    assert_eq!(sim.movement_status(incoming).unwrap().arrivals, 1);
    for id in occupied {
        assert_eq!(sim.ground_subcell(id).unwrap().0, full);
    }
    (hashes, actual)
}

#[test]
fn a_full_cell_diverts_a_sixth_unit_deterministically() {
    let first = full_cell_run();
    let second = full_cell_run();
    assert_eq!(first, second);
}

#[test]
fn retiring_a_mover_during_its_half_cell_step_releases_the_destination_slot() {
    let (mut sim, symbols) = setup(false);
    let goal = cell(6, 5);
    let mut bystanders = Vec::new();
    for _ in 0..4 {
        bystanders.push(spawn(&mut sim, &symbols, "Five", 0, goal).unwrap());
    }
    let saved: Vec<_> = bystanders
        .iter()
        .map(|&id| (id, sim.ground_subcell(id).unwrap()))
        .collect();
    let first = spawn(&mut sim, &symbols, "SlowFive", 0, cell(4, 5)).unwrap();
    let second = spawn(&mut sim, &symbols, "SlowFive", 0, cell(8, 5)).unwrap();
    order(&mut sim, &[first], goal);
    let midpoint = (5_i64 << 32) + (1_i64 << 31);
    let boundary = 6_i64 << 32;
    let mut mid_step = false;
    for _ in 0..100 {
        let position = sim.position(first).unwrap();
        if sim
            .ground_subcell(first)
            .is_some_and(|(at, _, _)| at == cell(5, 5))
            && position.x.to_bits() > midpoint
            && position.x.to_bits() < boundary
        {
            mid_step = true;
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(mid_step, "mover did not enter the second half of its step");
    sim.step(&[Command::Despawn { entity: first }]).unwrap();
    assert!(!sim.is_alive(first));
    for (id, previous) in &saved {
        assert_eq!(sim.ground_subcell(*id), Some(*previous));
    }
    order(&mut sim, &[second], goal);
    for _ in 0..1000 {
        if sim
            .movement_status(second)
            .is_some_and(|status| status.arrivals > 0)
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.ground_subcell(second).unwrap().0, goal);
    assert_eq!(sim.movement_status(second).unwrap().arrivals, 1);
    for (id, previous) in saved {
        assert_eq!(sim.ground_subcell(id), Some(previous));
    }
}

#[test]
fn tank_crosses_one_cell_and_retires_every_crushable_subcell_occupant() {
    let (mut sim, symbols) = setup_contact();
    let tank = spawn(&mut sim, &symbols, "Tank", 0, cell(1, 2)).unwrap();
    let mut victims = Vec::new();
    for _ in 0..5 {
        victims.push(spawn(&mut sim, &symbols, "Five", 2, cell(6, 2)).unwrap());
    }
    order(&mut sim, &[tank], cell(12, 2));
    let mut entered = false;
    for _ in 0..1000 {
        entered |= sim.position(tank).unwrap().cell_floor() == cell(6, 2);
        if sim
            .movement_status(tank)
            .is_some_and(|status| status.arrivals > 0)
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(entered, "the tank never traversed the victim cell");
    assert!(victims.iter().all(|&id| !sim.is_alive(id)));
    assert_eq!(sim.position(tank).unwrap().cell_floor(), cell(12, 2));
}

#[test]
fn mixed_immunity_or_same_house_prevents_a_tank_crossing_the_cell() {
    for allied in [false, true] {
        let (mut sim, symbols) = setup_contact();
        let tank = spawn(&mut sim, &symbols, "Tank", 0, cell(1, 2)).unwrap();
        let house = if allied { 0 } else { 2 };
        let mut group = Vec::new();
        for _ in 0..4 {
            group.push(spawn(&mut sim, &symbols, "Five", house, cell(6, 2)).unwrap());
        }
        let immune = spawn(&mut sim, &symbols, "Immune", house, cell(6, 2)).unwrap();
        order(&mut sim, &[tank], cell(12, 2));
        for _ in 0..160 {
            assert!(sim.position(tank).unwrap().cell_floor().x < 6);
            assert!(sim.is_alive(immune));
            if allied {
                assert!(group.iter().all(|&id| sim.is_alive(id)));
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.movement_status(tank).unwrap().arrivals, 0);
    }
}
