// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Translated orders from the field capture, using only the public pack.
use super::*;

#[test]
fn skirmish_pack_four_clients_complete_the_same_move_and_recover() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = skirmish_with_side(&compiled, 2, 0);
    spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    place_building(&mut sim, s, "GAPOWR", PLAYER, 10, 15);
    let host = place_building(&mut sim, s, "GAAIRC", PLAYER, 15, 10);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(PLAYER),
        counter: s.counter("Money").unwrap(),
        delta: 15000,
    }])
    .unwrap();
    for _ in 0..4 {
        sim.step(&[mechanics::request(s, host, "TrainORCA")])
            .unwrap();
    }
    for _ in 0..3040 {
        sim.step(&[]).unwrap();
    }
    let pads: Vec<_> = sim
        .entities()
        .filter(|&e| sim.template(e) == s.template("ORCA"))
        .map(|e| (e, sim.spatial_pose(e).unwrap()))
        .collect();
    assert_eq!(pads.len(), 4);
    // Redirect a moving group, retaining the previous heading on approach.
    sim.step(&[Command::Move {
        house: PLAYER,
        entities: pads.iter().map(|p| p.0).collect(),
        target: CellCoord { x: 25, y: 16 },
        append: false,
    }])
    .unwrap();
    for _ in 0..45 {
        sim.step(&[]).unwrap();
    }
    let target = CellCoord { x: 10, y: 5 };
    sim.step(&[Command::Move {
        house: PLAYER,
        entities: pads.iter().map(|p| p.0).collect(),
        target,
        append: false,
    }])
    .unwrap();
    let mut visits = [false; 4];
    for _ in 0..500 {
        sim.step(&[]).unwrap();
        for (visit, &(id, _)) in visits.iter_mut().zip(&pads) {
            *visit |= sim.position(id).unwrap().cell_floor() == target;
        }
    }
    assert_eq!(visits, [true; 4]);
    for (id, pad) in pads {
        assert_eq!(sim.spatial_pose(id), Some(pad));
    }
}

#[test]
fn skirmish_pack_tracking_does_not_survive_target_generation() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = flat_skirmish_sim(&compiled, 2);
    let shooter = spawn_template(&mut sim, s, "FV", PLAYER, 8, 10);
    let victim = spawn_template(&mut sim, s, "ENGINEER", PLAYER, 13, 10);
    sim.step(&[Command::ForceAttack {
        house: PLAYER,
        entities: vec![shooter],
        target: AbilityTarget::Entity(victim),
    }])
    .unwrap();
    let missile = (0..15)
        .find_map(|_| {
            sim.step(&[]).unwrap();
            sim.entities()
                .find(|&e| sim.projectile_altitude(e).is_some())
        })
        .expect("tracked shot");
    sim.step(&[Command::Despawn { entity: victim }]).unwrap();
    let replacement = spawn_template(&mut sim, s, "ENGINEER", PLAYER, 13, 10);
    assert!(!sim.is_alive(missile));
    let hp = sim.health(replacement);
    for _ in 0..24 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(replacement), hp);
}
