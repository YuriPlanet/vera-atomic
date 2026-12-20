// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::naval::embark;
use super::*;

#[test]
fn mixed_bunker_uses_each_occupants_weapon_and_releases_them() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 5, 5000, &[]);
        sim.step(&[spawn(&s, PLAYER, "SMCV", 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, "SMCV");
        request(&mut sim, &s, mcv, "DeploySoviet");
        let yard = unit(&sim, &s, "NACNST");
        let bunker = build(&mut sim, &s, yard, "NABNKR", 15, 11);
        for (n, name) in ["E2", "GI", "INIT", "ENGINEER"].iter().enumerate() {
            sim.step(&[spawn(&s, PLAYER, name, 16, 13)]).unwrap();
            let id = unit(&sim, &s, name);
            embark(&mut sim, &s, id, bunker);
            assert_eq!(sim.spatial_pose(id).is_none(), n < 3, "{name}");
        }
        assert_eq!(sim.container_templates(bunker).count(), 3);
        sim.set_presentation_enabled(true);
        let mut shots = Vec::new();
        for n in 0..14 {
            if n == 0 {
                sim.step(&[spawn(&s, HouseId(1), "AMCV", 20, 11)]).unwrap();
            } else {
                sim.step(&[]).unwrap();
            }
            for event in sim.presentation_events() {
                if let engine_sim::PresentationEvent::WeaponFired {
                    source,
                    port: Some(port),
                    ability,
                    ..
                } = event
                {
                    assert_eq!(*source, bunker);
                    shots.push((n, *port, *ability));
                }
            }
        }
        assert_eq!(
            shots.iter().take(3).map(|x| x.1).collect::<Vec<_>>(),
            [0, 1, 2],
            "{shots:?}"
        );
        assert!(shots.windows(2).all(|x| x[0].0 < x[1].0));
        for (i, key) in ["E2Port", "GIPort", "INITPort"].iter().enumerate() {
            assert_eq!(shots[i].2, s.ability(key).unwrap());
        }
        let victim = sim
            .entities()
            .find(|&e| sim.template(e) == s.template("AMCV"))
            .unwrap();

        let (left, max) = sim.health(victim).unwrap();
        assert!(
            max - left > 20,
            "{left}/{max} {:?}",
            sim.weapon_diagnostics()
        );
        request(&mut sim, &s, bunker, "ExitCarrier");
        tick(&mut sim, 3);
        assert_eq!(sim.container_templates(bunker).count(), 0);
        for id in ["GI", "E2", "INIT"].map(|name| unit(&sim, &s, name)) {
            assert!(sim.spatial_pose(id).is_some());
            assert!(!sim.has_tag(ScopeTarget::Entity(id), s.tag("InPort").unwrap()));
        }
    }
}

#[test]
fn neutral_structures_change_owner_only_while_occupied() {
    let (mut sim, s) = economy(5, 5000, &[]);
    let neutral = HouseId(1);
    sim.step(&[
        spawn(&s, neutral, "CAARMY01", 10, 10),
        spawn(&s, neutral, "NeutralMarker", 2, 2),
    ])
    .unwrap();
    tick(&mut sim, 3);
    let host = sim
        .entities()
        .find(|&e| sim.template(e) == s.template("CAARMY01"))
        .unwrap();
    for name in ["GI", "INIT"] {
        sim.step(&[spawn(&s, PLAYER, name, 11, 12)]).unwrap();
        let id = unit(&sim, &s, name);
        embark(&mut sim, &s, id, host);
        assert_eq!(sim.owner(host), Some(PLAYER), "{name}");
        assert_eq!(sim.container_templates(host).count(), 1);
        request(&mut sim, &s, host, "ExitCarrier");
        tick(&mut sim, 5);
        assert_eq!(sim.owner(host), Some(neutral));
        assert_eq!(sim.container_templates(host).count(), 0);
        sim.step(&[Command::Despawn { entity: id }]).unwrap();
    }
}

#[test]
fn red_health_forces_evacuation_and_blocks_reoccupation() {
    let (mut sim, s) = economy(5, 5000, &[]);
    sim.step(&[
        spawn(&s, PLAYER, "CAARMY01", 10, 10),
        spawn(&s, PLAYER, "GI", 11, 12),
        spawn(&s, PLAYER, "HTNK", 15, 10),
    ])
    .unwrap();
    let host = unit(&sim, &s, "CAARMY01");
    let id = unit(&sim, &s, "GI");
    embark(&mut sim, &s, id, host);
    assert!(sim.spatial_pose(id).is_none());
    sim.step(&[Command::ForceAttack {
        house: PLAYER,
        entities: vec![unit(&sim, &s, "HTNK")],
        target: AbilityTarget::Entity(host),
    }])
    .unwrap();
    for _ in 0..500 {
        let (hp, max) = sim.health(host).unwrap();
        if hp * 4 <= max {
            break;
        }
        assert_eq!(sim.container_templates(host).count(), 1);
        sim.step(&[]).unwrap();
    }
    let gun = unit(&sim, &s, "HTNK");
    sim.step(&[Command::Despawn { entity: gun }]).unwrap();
    tick(&mut sim, 5);
    let (hp, max) = sim.health(host).unwrap();
    assert!(hp * 4 <= max, "hp={hp}");
    assert!(sim.spatial_pose(id).is_some());
    embark(&mut sim, &s, id, host);
    assert!(sim.spatial_pose(id).is_some());
}

#[test]
fn armored_port_counts_vehicles_and_keeps_their_real_weapons() {
    for input in inputs() {
        let blocked = input.rules.templates()[input.symbols.template("NATBNK").unwrap().0 as usize]
            .fire_from_host
            .unwrap()
            .blocked_by
            .unwrap();
        let (mut sim, s) = match_with(input, 9, 5000, &[]);
        sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
        let pcv = unit(&sim, &s, "PCV");
        request(&mut sim, &s, pcv, "DeployYard");
        let yard = unit(&sim, &s, "YACNST");
        let host = build(&mut sim, &s, yard, "NATBNK", 15, 11);
        for name in ["GI", "ROBO", "HTNK", "GTNK"] {
            sim.step(&[spawn(&s, PLAYER, name, 16, 13)]).unwrap();
            let passenger = unit(&sim, &s, name);
            embark(&mut sim, &s, passenger, host);
            assert_eq!(
                sim.spatial_pose(passenger).is_none(),
                name == "HTNK",
                "{name}"
            );
            if name != "HTNK" {
                sim.step(&[Command::Despawn { entity: passenger }]).unwrap();
            }
        }
        assert_eq!(sim.container_slots(host).count(), 1);
        assert_eq!(
            sim.seat_pose(host, 0).unwrap().0,
            s.template("HTNK").unwrap()
        );
        sim.set_presentation_enabled(true);
        sim.step(&[spawn(&s, HouseId(1), "AMCV", 21, 11)]).unwrap();
        let mut fired = false;
        let (left, total) = sim.observe_status_remaining(host, blocked).unwrap();
        assert_eq!(total, 44);
        assert!(left > 20);
        assert!(sim.seat_origin(host, 0).is_some());
        let id = sim.seat_handle(host, 0).unwrap();
        for _ in 0..90 {
            if sim.observe_status_remaining(host, blocked).is_some() {
                assert!(!sim.presentation_events().iter().any(|cue|matches!(cue,engine_sim::PresentationEvent::WeaponFired{source,..} if *source==host)));
            }
            fired|=sim.presentation_events().iter().any(|cue|matches!(cue,engine_sim::PresentationEvent::WeaponFired{source,ability,..} if *source==host && Some(*ability)==s.ability("HTNKPrimary")));
            sim.step(&[]).unwrap();
        }
        assert!(fired, "{:?}", sim.weapon_diagnostics());
        assert!(sim.observe_status_remaining(host, blocked).is_none());
        assert_eq!(sim.seat_handle(host, 0), Some(id));
        request(&mut sim, &s, host, "ExitCarrier");
        tick(&mut sim, 4);
        assert!(sim.seat_pose(host, 0).is_none());
        assert!(sim.position(unit(&sim, &s, "HTNK")).is_some());
    }
}

#[test]
fn mobile_carrier_fires_passenger_weapons_from_current_position() {
    let (mut sim, s) = economy(0, 5000, &[]);
    sim.step(&[spawn(&s, PLAYER, "BFRT", 10, 10)]).unwrap();
    let host = unit(&sim, &s, "BFRT");
    for _ in 0..5 {
        sim.step(&[spawn(&s, PLAYER, "GI", 11, 10)]).unwrap();
        let id = sim
            .entities()
            .find(|&e| sim.template(e) == s.template("GI") && sim.position(e).is_some())
            .unwrap();
        embark(&mut sim, &s, id, host);
    }
    assert_eq!(sim.container_templates(host).count(), 5);
    sim.set_presentation_enabled(true);
    sim.step(&[
        spawn(&s, HouseId(1), "AMCV", 23, 10),
        Command::Move {
            house: PLAYER,
            entities: vec![host],
            target: CellCoord { x: 22, y: 10 },
            append: false,
        },
    ])
    .unwrap();
    let mut fired = 0;
    for _ in 0..180 {
        sim.step(&[]).unwrap();
        for cue in sim.presentation_events() {
            if let engine_sim::PresentationEvent::WeaponFired {
                source,
                port: Some(_),
                ..
            } = cue
            {
                assert_eq!(*source, host);
                assert!(sim.position(host).unwrap().cell_floor().x >= 15);
                fired += 1;
            }
        }
    }
    assert!(fired >= 5, "{fired} {:?}", sim.weapon_diagnostics());
}
