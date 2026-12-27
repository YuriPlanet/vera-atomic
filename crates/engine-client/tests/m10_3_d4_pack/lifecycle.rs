// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn released_cmisl_survives_target_and_platform_loss() {
    let (_, compiled) = pack();
    let symbols = compiled.symbols.clone();
    let (mut sim, _) = new_sim(compiled, 36, 16, 11);
    let round = symbols.template("CMISL_Projectile").unwrap();
    sim.set_presentation_enabled(true);
    let (host, target, _) = spawn_bsub_scene(&mut sim, &symbols);
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![host],
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    let rounds = entities_of(&sim, round);
    let mut released = Vec::new();
    for _ in 0..140 {
        sim.step(&[]).unwrap();
        for event in sim.presentation_events() {
            if let PresentationEvent::ProjectileLaunched { projectile, .. } = event
                && rounds.contains(projectile)
            {
                released.push(*projectile);
            }
        }
        if released.len() == 2 {
            break;
        }
    }
    assert_eq!(released.len(), 2);
    sim.step(&[
        Command::Despawn { entity: target },
        Command::Despawn { entity: host },
    ])
    .unwrap();
    assert!(sim.health(target).is_none());
    assert!(sim.spatial_pose(host).is_none());
    for &id in &rounds {
        assert!(sim.is_alive(id), "released missile outlives its platform");
    }
    let mut arrivals = Vec::new();
    for _ in 0..200 {
        sim.step(&[]).unwrap();
        for event in sim.presentation_events() {
            if let PresentationEvent::ProjectileArrived {
                projectile, pose, ..
            } = event
                && rounds.contains(projectile)
            {
                arrivals.push((*projectile, pose.position.cell_floor()));
            }
        }
        if arrivals.len() == 2 {
            break;
        }
    }
    assert_eq!(arrivals.len(), 2);
    assert!(
        arrivals
            .iter()
            .all(|(_, cell)| *cell == CellCoord { x: 20, y: 8 })
    );
}

#[test]
fn platform_loss_between_releases_kills_held_slot_and_reuses_generation_cleanly() {
    let (_, compiled) = pack();
    let symbols = compiled.symbols.clone();
    let (mut sim, _) = new_sim(compiled, 36, 16, 11);
    let bsub = symbols.template("BSUB").unwrap();
    let round = symbols.template("CMISL_Projectile").unwrap();
    sim.set_presentation_enabled(true);
    let (host, target, _) = spawn_bsub_scene(&mut sim, &symbols);
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![host],
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    let spawn_frame = sim.frame();
    let rounds = entities_of(&sim, round);
    assert_eq!(rounds.len(), 2);
    let mut released = Vec::new();
    while sim.frame() < spawn_frame + 119 {
        sim.step(&[]).unwrap();
        for event in sim.presentation_events() {
            if let PresentationEvent::ProjectileLaunched { projectile, .. } = event
                && rounds.contains(projectile)
            {
                released.push((sim.frame(), *projectile));
            }
        }
    }
    assert_eq!(released.len(), 1, "only the first slot has released");
    let first_id = released[0].1;
    let held_id = *rounds.iter().find(|&&id| id != first_id).unwrap();
    let spawn_pos = command_position(5, 8);
    sim.step(&[
        Command::Despawn { entity: host },
        Command::Spawn {
            template: bsub,
            house: HouseId(0),
            position: spawn_pos,
        },
    ])
    .unwrap();
    assert!(!sim.is_alive(held_id), "held round dies with the platform");
    assert!(sim.is_alive(first_id), "released round flies independently");
    for event in sim.presentation_events() {
        if let PresentationEvent::ProjectileLaunched { projectile, .. } = event {
            assert_ne!(*projectile, held_id, "aborted slot never hands off");
        }
    }
    let new_host = first_of(&sim, bsub, HouseId(0));
    assert_ne!(new_host, host);
    let mut new_rounds = Vec::new();
    for _ in 0..24 {
        sim.step(&[]).unwrap();
        for id in entities_of(&sim, round) {
            if id != first_id && !rounds.contains(&id) && !new_rounds.contains(&id) {
                new_rounds.push(id);
            }
        }
        if new_rounds.len() == 2 {
            break;
        }
    }
    assert_eq!(
        new_rounds.len(),
        2,
        "fresh generation gets both slots without old cooldown"
    );
    let hp_before = sim.health(target).unwrap();
    let mut arrived = false;
    for _ in 0..260 {
        sim.step(&[]).unwrap();
        for event in sim.presentation_events() {
            if let PresentationEvent::ProjectileArrived {
                projectile, pose, ..
            } = event
                && *projectile == first_id
            {
                assert_eq!(pose.position.cell_floor(), CellCoord { x: 20, y: 8 });
                arrived = true;
            }
        }
        if arrived {
            break;
        }
    }
    assert!(arrived, "old released round still reaches its target cell");
    assert!(sim.health(target).unwrap().0 < hp_before.0);
}

fn command_position(x: i32, y: i32) -> Position {
    position(x, y)
}

#[test]
fn aegis_intercepts_only_released_cmisl_without_resetting_rearm_clock() {
    let (_, compiled) = pack();
    let symbols = compiled.symbols.clone();
    let (mut sim, _) = new_sim(compiled, 40, 16, 15);
    let bsub = symbols.template("BSUB").unwrap();
    let amcv = symbols.template("AMCV").unwrap();
    let aegis = symbols.template("AEGIS").unwrap();
    let round = symbols.template("CMISL_Projectile").unwrap();
    sim.set_presentation_enabled(true);
    sim.step(&[
        spawn(bsub, HouseId(0), 5, 8),
        spawn(amcv, HouseId(1), 25, 8),
        spawn(amcv, HouseId(0), 25, 12),
        spawn(aegis, HouseId(1), 13, 8),
        spawn(aegis, HouseId(1), 13, 10),
    ])
    .unwrap();
    let host = first_of(&sim, bsub, HouseId(0));
    let target = first_of(&sim, amcv, HouseId(1));
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![host],
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    let spawn_frame = sim.frame();
    let rounds = entities_of(&sim, round);
    assert_eq!(rounds.len(), 2);
    let first_release = spawn_frame + 119;
    let mut released = Vec::new();
    let mut destroyed = Vec::new();
    let mut arrivals = 0;
    let mut launches = Vec::new();
    let hp_before = sim.health(target).unwrap();
    for _ in 0..340 {
        let frame = sim.frame();
        if frame < first_release {
            for &id in &rounds {
                assert_eq!(sim.health(id), Some((50, 50)), "held round {frame}");
            }
        }
        sim.step(&[]).unwrap();
        for event in sim.presentation_events() {
            match event {
                PresentationEvent::ProjectileLaunched {
                    projectile, source, ..
                } => {
                    if rounds.contains(projectile) {
                        released.push((sim.frame(), *projectile));
                    }
                    if *source == host {
                        launches.push((sim.frame(), *projectile));
                    }
                }
                PresentationEvent::ProjectileArrived { projectile, .. }
                    if rounds.contains(projectile) =>
                {
                    arrivals += 1;
                }
                PresentationEvent::EntityDestroyed {
                    entity,
                    warhead: Some(_),
                    ..
                } if rounds.contains(entity) => {
                    destroyed.push(*entity);
                }
                _ => {}
            }
        }
        if destroyed.len() == 2 && launches.len() > 2 {
            break;
        }
    }
    assert_eq!(
        released.len(),
        2,
        "both rounds released before interception"
    );
    assert_eq!(destroyed.len(), 2, "both released rounds were intercepted");
    assert_eq!(arrivals, 0, "intercepted rounds never arrive");
    assert_eq!(sim.health(target), Some(hp_before));
    assert!(
        launches.len() >= 3,
        "rearmed platform launches a second salvo: {launches:?}"
    );
    assert_eq!(
        launches[2].0,
        launches[0].0 + 200,
        "interception does not restart the slot clock: {launches:?}"
    );
}

#[test]
fn bsub_cruise_fire_breaks_concealment_then_sonar_is_required_again() {
    let (_, compiled) = pack();
    let symbols = compiled.symbols.clone();
    let (mut sim, _) = new_sim(compiled, 36, 16, 11);
    let dest = symbols.template("DEST").unwrap();
    sim.set_presentation_enabled(true);
    // Ordinary vision without sonar distinguishes concealment from fog.
    let boomer = symbols.template("BSUB").unwrap();
    let land = symbols.template("AMCV").unwrap();
    sim.step(&[
        spawn(boomer, HouseId(0), 5, 8),
        spawn(symbols.template("LCRF").unwrap(), HouseId(1), 8, 9),
    ])
    .unwrap();
    let host = first_of(&sim, boomer, HouseId(0));
    let mut budget = 100_000;
    assert_eq!(
        sim.visible_to(HouseId(1), host, &mut budget),
        Ok(false),
        "submerged Boomer starts hidden"
    );
    sim.step(&[
        spawn(land, HouseId(1), 20, 8),
        spawn(land, HouseId(0), 20, 12),
    ])
    .unwrap();
    let target = first_of(&sim, land, HouseId(1));
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![host],
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    let missile = symbols.template("CMISL_Projectile").unwrap();
    let mut exposed = false;
    for _ in 0..140 {
        if !entities_of(&sim, missile).is_empty() && !exposed {
            assert_eq!(sim.visible_to(HouseId(1), host, &mut budget), Ok(true));
            exposed = true;
        }
        sim.step(&[]).unwrap();
    }
    assert!(exposed);
    assert_eq!(sim.visible_to(HouseId(1), host, &mut budget), Ok(false));
    sim.step(&[spawn(dest, HouseId(1), 9, 8)]).unwrap();
    assert_eq!(
        sim.visible_to(HouseId(1), host, &mut budget),
        Ok(true),
        "enemy sonar inside 8 exposes the submerged boat"
    );
    let destroyer = first_of(&sim, dest, HouseId(1));
    sim.step(&[Command::Despawn { entity: destroyer }]).unwrap();
    assert_eq!(
        sim.visible_to(HouseId(1), host, &mut budget),
        Ok(false),
        "removing the sensor returns the boat to hiding"
    );
}
