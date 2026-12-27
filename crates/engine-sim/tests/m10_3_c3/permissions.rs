// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Host command permission and independent gunner cases.
use engine_map::CellCoord;
use engine_sim::{Command, HouseId};

use super::support::*;

#[test]
fn host_order_priority_cooldown_exhaustion_and_attack_scope() {
    let (mut sim, symbols) = scenario();
    let house = HouseId(0);
    let carrier_t = symbols.template("C3FocusCarrier").unwrap();
    let gi_t = symbols.template("GI").unwrap();
    let target_t = symbols.template("C3Target").unwrap();
    let priority_t = symbols.template("C3PriorityTarget").unwrap();
    let gi_ability = symbols.ability("GIDeployedPrimary").unwrap();
    let focus_ability = symbols.ability("C3FocusPrimary").unwrap();
    let carrier = spawn(&mut sim, carrier_t, 0, CellCoord { x: 10, y: 10 });
    let gi = spawn(&mut sim, gi_t, 0, CellCoord { x: 9, y: 10 });
    assert!(
        load(&mut sim, house, carrier, gi),
        "{:?}",
        sim.ability_diagnostics()
    );
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[
        Command::Spawn {
            template: target_t,
            house: HouseId(1),
            position: center(CellCoord { x: 12, y: 10 }),
        },
        Command::Spawn {
            template: priority_t,
            house: HouseId(1),
            position: center(CellCoord { x: 15, y: 10 }),
        },
    ])
    .unwrap();
    let spawned: Vec<_> = sim.entities().filter(|id| !before.contains(id)).collect();
    let near = spawned
        .iter()
        .find(|&&id| sim.template(id) == Some(target_t))
        .copied()
        .unwrap();
    let priority = spawned
        .iter()
        .find(|&&id| sim.template(id) == Some(priority_t))
        .copied()
        .unwrap();
    let mut initial = shots(&sim);
    // A GI aboard an open carrier fires the deployed machine gun on stage 2.
    initial.extend(collect_shots(&mut sim, 2).into_iter().map(|(_, shot)| shot));
    assert!(
        initial
            .iter()
            .any(|shot| shot.ability == focus_ability && shot.target == Some(priority)),
        "carrier auto-acquires its filtered target: {initial:?}"
    );
    assert!(
        initial
            .iter()
            .any(|shot| shot.ability == gi_ability && shot.target == Some(near)),
        "passenger independently auto-acquires nearest target: {initial:?}"
    );
    assert!(
        !initial
            .iter()
            .any(|shot| shot.ability == gi_ability && shot.target == Some(priority)),
        "carrier auto-target is not a passenger order: {initial:?}"
    );

    // Explicit same-owner host Attack is a preference the passenger inherits.
    let command = step_shots(
        &mut sim,
        &[Command::Attack {
            house,
            entities: vec![carrier],
            target: priority,
        }],
    );
    assert!(command.is_empty() || command.iter().all(|shot| shot.target != Some(priority)));
    let mut after_attack = Vec::new();
    for (frame, shot) in collect_shots(&mut sim, 25) {
        if shot.ability == gi_ability {
            after_attack.push((frame, shot));
        }
    }
    let first_priority = after_attack
        .iter()
        .find(|(_, shot)| shot.target == Some(priority))
        .copied()
        .expect("GI waits its cooldown and then fires at the ordered target");
    assert!(
        first_priority.0 >= 14,
        "cooldown does not fall back to another target: {after_attack:?}"
    );
    assert!(
        after_attack
            .iter()
            .all(|(_, shot)| shot.target == Some(priority)),
        "all shots after the order use the ordered target: {after_attack:?}"
    );

    // Candidate exhaustion releases the forced target and resumes independent selection.
    sim.step(&[Command::Despawn { entity: priority }]).unwrap();
    let exhausted = collect_shots(&mut sim, 25);
    assert!(
        exhausted
            .iter()
            .any(|(_, shot)| shot.ability == gi_ability && shot.target == Some(near)),
        "passenger falls back to its own candidate when the ordered target dies: {exhausted:?}"
    );

    // Re-spawn a priority target, then verify last-command-wins and Stop in one frame.
    let priority2 = spawn(&mut sim, priority_t, 1, CellCoord { x: 15, y: 10 });
    let _ = collect_shots(&mut sim, 2);
    let _ = step_shots(
        &mut sim,
        &[
            Command::Attack {
                house,
                entities: vec![carrier],
                target: priority2,
            },
            Command::Stop {
                house,
                entities: vec![carrier],
            },
        ],
    );
    let stopped = collect_shots(&mut sim, 25);
    assert!(
        stopped
            .iter()
            .filter(|(_, shot)| shot.ability == gi_ability)
            .all(|(_, shot)| shot.target == Some(near)),
        "Stop wins in the same frame and releases the host order: {stopped:?}"
    );

    // Make the ordered enemy an ally: an ordinary Attack must expire, not act as ForceAttack.
    let _ = step_shots(
        &mut sim,
        &[Command::Attack {
            house,
            entities: vec![carrier],
            target: priority2,
        }],
    );
    let ordered = collect_shots(&mut sim, 25);
    assert!(
        ordered
            .iter()
            .any(|(_, shot)| shot.ability == gi_ability && shot.target == Some(priority2)),
        "explicit order reaches the second priority target: {ordered:?}"
    );
    let health_before = (sim.health(priority2), sim.health(near));
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 0,
    }])
    .unwrap();
    let allied = collect_shots(&mut sim, 30);
    assert!(
        allied
            .iter()
            .all(|(_, shot)| shot.ability != gi_ability && shot.ability != focus_ability),
        "ordinary Attack expires after alliance change instead of ForceAttack: {allied:?}"
    );
    assert_eq!((sim.health(priority2), sim.health(near)), health_before);
}

#[test]
fn ground_and_air_gunners_fire_independently_inside_a_host() {
    let (mut sim, symbols) = scenario();
    let house = HouseId(0);
    let bfrt = spawn(
        &mut sim,
        symbols.template("BFRT").unwrap(),
        0,
        CellCoord { x: 10, y: 10 },
    );
    let gi = spawn(
        &mut sim,
        symbols.template("GI").unwrap(),
        0,
        CellCoord { x: 9, y: 10 },
    );
    let flak = spawn(
        &mut sim,
        symbols.template("C3Flak").unwrap(),
        0,
        CellCoord { x: 9, y: 11 },
    );
    assert!(
        load(&mut sim, house, bfrt, gi),
        "{:?}",
        sim.ability_diagnostics()
    );
    assert!(
        load(&mut sim, house, bfrt, flak),
        "{:?}",
        sim.ability_diagnostics()
    );
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[
        Command::Spawn {
            template: symbols.template("C3Target").unwrap(),
            house: HouseId(1),
            position: center(CellCoord { x: 12, y: 10 }),
        },
        Command::Spawn {
            template: symbols.template("C3AirTarget").unwrap(),
            house: HouseId(1),
            position: center(CellCoord { x: 11, y: 11 }),
        },
    ])
    .unwrap();
    let spawned: Vec<_> = sim.entities().filter(|id| !before.contains(id)).collect();
    let ground = spawned
        .iter()
        .find(|&&id| sim.template(id) == symbols.template("C3Target"))
        .copied()
        .unwrap();
    let air = spawned
        .iter()
        .find(|&&id| sim.template(id) == symbols.template("C3AirTarget"))
        .copied()
        .unwrap();
    let gi_ability = symbols.ability("GIDeployedPrimary").unwrap();
    let air_ability = symbols.ability("C3AirShot").unwrap();
    let mut saw_ground = false;
    let mut saw_air = false;
    let mut all = shots(&sim);
    all.extend(collect_shots(&mut sim, 30).into_iter().map(|(_, s)| s));
    for shot in &all {
        if shot.ability == gi_ability {
            saw_ground |= shot.target == Some(ground);
            assert_ne!(
                shot.target,
                Some(air),
                "ground gunner never fires at air: {shot:?}"
            );
        }
        if shot.ability == air_ability {
            saw_air |= shot.target == Some(air);
            assert_ne!(
                shot.target,
                Some(ground),
                "air gunner never fires at ground: {shot:?}"
            );
        }
    }
    assert!(
        saw_ground && saw_air,
        "both independent gunners fired: {all:?}"
    );
}
