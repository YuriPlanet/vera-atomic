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
        counter: s.counter("Economy_Credits").unwrap(),
        delta: 15000,
    }])
    .unwrap();
    for _ in 0..4 {
        sim.step(&[mechanics::request(s, host, "ORCA_Train")])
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
    for &(id, pad) in &pads {
        assert_eq!(sim.spatial_pose(id), Some(pad));
    }
    // Repeat the field command intervals relative to the first pad.
    let (id, pad) = pads[0];
    let home = pad.position.cell_floor();
    let mut shots = Vec::new();
    sim.set_presentation_enabled(true);
    let mut departed = false;
    let mut last = sim.facing(id).unwrap();
    for tick in 0..1100 {
        let goal = |x, y| CellCoord {
            x: home.x + x,
            y: home.y + y,
        };
        let order = match tick {
            0 | 58 | 122 | 168 => Some(Command::Move {
                house: PLAYER,
                entities: vec![id],
                append: false,
                target: match tick {
                    0 => goal(1, -2),
                    58 => goal(0, -3),
                    122 => goal(2, -2),
                    _ => goal(3, -3),
                },
            }),
            290 | 400 => Some(Command::ForceAttack {
                house: PLAYER,
                entities: vec![id],
                target: AbilityTarget::Cell(goal(3, -3)),
            }),
            _ => None,
        };
        sim.step(order.as_slice()).unwrap();
        let pose = sim.spatial_pose(id).unwrap();
        if tick == 0 {
            assert_eq!(pose.z.to_bits() - pad.z.to_bits(), 20 << 24);
        }
        if pose.position != pad.position && !departed {
            assert!(pose.z.to_bits() - pad.z.to_bits() >= 750 << 24);
            assert!(pose.z.to_bits() - pad.z.to_bits() < 1500 << 24);
            departed = true;
        }
        let yaw = sim.facing(id).unwrap();
        // ROT=3 with fixed-point heading quantization.
        assert!(
            yaw.wrapping_sub(last).min(last.wrapping_sub(yaw)) <= 780,
            "{tick} {last}->{yaw}"
        );
        last = yaw;
        for ev in sim.presentation_events() {
            if matches!(ev,engine_sim::PresentationEvent::WeaponFired{source,..} if *source==id) {
                assert_ne!(
                    pose.position.cell_floor(),
                    goal(3, -3),
                    "overshot before release"
                );
                shots.push(tick);
            }
        }
        if tick >= 800 {
            assert_eq!(pose, pad, "failed to dock at {tick}");
        }
    }
    assert!(departed);
    // The second explicit order, issued while empty, waits for replenishment.
    assert_eq!(shots.len(), 2, "{shots:?}");
    assert!(shots[0] >= 290 && shots[0] < 347 && shots[1] >= shots[0] + 270);
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(id),
            s.counter("Flight_Payload").unwrap()
        ),
        Some(1)
    );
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
