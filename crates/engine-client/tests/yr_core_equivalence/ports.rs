// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::naval::embark;
use super::*;

#[path = "ports/facilities.rs"]
mod facilities;

#[test]
fn mixed_bunker_uses_each_occupants_weapon_and_releases_them() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 5, 5000, &[]);
        sim.step(&[spawn(&s, PLAYER, "SMCV", 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, "SMCV");
        request(&mut sim, &s, mcv, "SMCV_Deploy");
        let yard = unit(&sim, &s, "NACNST");
        let bunker = build(&mut sim, &s, yard, "NABNKR", 15, 11);
        for (n, name) in ["E2", "E1", "INIT", "ENGINEER"].iter().enumerate() {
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
        for (i, key) in ["UCM1Carbine", "UCPara", "UCPsychicJab"].iter().enumerate() {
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
        request(&mut sim, &s, bunker, "Ability_ExitCarrier");
        tick(&mut sim, 3);
        assert_eq!(sim.container_templates(bunker).count(), 0);
        for id in ["E1", "E2", "INIT"].map(|name| unit(&sim, &s, name)) {
            assert!(sim.spatial_pose(id).is_some());
            assert!(!sim.has_tag(ScopeTarget::Entity(id), s.tag("Garrison_InPort").unwrap()));
        }
    }
}

#[test]
fn neutral_structures_change_owner_only_while_occupied() {
    let (mut sim, s) = economy(5, 5000, &[]);
    let neutral = HouseId(1);
    sim.step(&[
        spawn(&s, neutral, "CAARMY01", 10, 10),
        spawn(&s, neutral, "Terrain_NeutralMarker", 2, 2),
    ])
    .unwrap();
    tick(&mut sim, 3);
    let host = sim
        .entities()
        .find(|&e| sim.template(e) == s.template("CAARMY01"))
        .unwrap();
    for name in ["E1", "INIT"] {
        sim.step(&[spawn(&s, PLAYER, name, 11, 12)]).unwrap();
        let id = unit(&sim, &s, name);
        embark(&mut sim, &s, id, host);
        assert_eq!(sim.owner(host), Some(PLAYER), "{name}");
        assert_eq!(sim.container_templates(host).count(), 1);
        request(&mut sim, &s, host, "Ability_ExitCarrier");
        tick(&mut sim, 5);
        assert_eq!(sim.owner(host), Some(neutral));
        assert_eq!(sim.container_templates(host).count(), 0);
        sim.step(&[Command::Despawn { entity: id }]).unwrap();
    }
}

#[test]
fn passive_occupancy_never_stops_forced_fire_or_protects_a_hostile_tenant() {
    for input in inputs() {
        let (mut sim, s) = match_roster(input, 0, 5000, &[], 3);
        let attacker = HouseId(1);
        let neutral = HouseId(2);
        sim.step(&[
            spawn(&s, neutral, "Terrain_NeutralMarker", 2, 2),
            spawn(&s, neutral, "CAARMY01", 10, 10),
            spawn(&s, PLAYER, "AMCV", 40, 40),
            spawn(&s, attacker, "SMCV", 50, 40),
            spawn(&s, attacker, "HTNK", 6, 10),
        ])
        .unwrap();
        let find_any = |name: &str| {
            sim.entities()
                .find(|&e| sim.template(e) == s.template(name))
                .unwrap()
        };
        let host = find_any("CAARMY01");
        let gun = find_any("HTNK");
        let hp = |sim: &Sim| sim.health(host).unwrap().0;
        let full = hp(&sim);
        tick(&mut sim, 100);
        assert_eq!(hp(&sim), full);
        sim.step(&[Command::ForceAttack {
            house: attacker,
            entities: vec![gun],
            target: AbilityTarget::Entity(host),
        }])
        .unwrap();
        for _ in 0..60 {
            if hp(&sim) < full {
                break;
            }
            tick(&mut sim, 1);
        }
        assert!(
            hp(&sim) < full,
            "a passive site must accept direct force fire"
        );
        sim.step(&[Command::Stop {
            house: attacker,
            entities: vec![gun],
        }])
        .unwrap();
        tick(&mut sim, 30);
        let damaged = hp(&sim);
        tick(&mut sim, 100);
        assert_eq!(hp(&sim), damaged);
        sim.step(&[spawn(&s, PLAYER, "INIT", 11, 12)]).unwrap();
        let rider = unit(&sim, &s, "INIT");
        embark(&mut sim, &s, rider, host);
        assert_eq!(sim.owner(host), Some(PLAYER));
        // The arriving infantry may have drawn one shot before it boarded.
        // Observe a new autonomous lock on the building after the cannon rearms.
        sim.set_presentation_enabled(true);
        let mut locked = false;
        for _ in 0..120 {
            sim.step(&[]).unwrap();
            locked |= sim.presentation_events().iter().any(|e| {
                matches!(
                    e, engine_sim::PresentationEvent::WeaponFired { source, target: Some(id), .. }
                    if *source == gun && *id == host
                )
            });
            if locked && hp(&sim) < damaged {
                break;
            }
        }
        assert!(locked);
        assert!(hp(&sim) < damaged, "occupied site has an enemy owner");
        request(&mut sim, &s, host, "Ability_ExitCarrier");
        tick(&mut sim, 5);
        assert_eq!(sim.owner(host), Some(neutral));
        sim.step(&[Command::Despawn { entity: rider }]).unwrap();
        tick(&mut sim, 30);
        let abandoned = hp(&sim);
        tick(&mut sim, 100);
        assert_eq!(hp(&sim), abandoned);
    }
}

#[test]
fn red_health_forces_evacuation_and_blocks_reoccupation() {
    let (mut sim, s) = economy(5, 5000, &[]);
    sim.step(&[
        spawn(&s, PLAYER, "CAARMY01", 10, 10),
        spawn(&s, PLAYER, "E1", 11, 12),
        spawn(&s, PLAYER, "HTNK", 15, 10),
    ])
    .unwrap();
    let host = unit(&sim, &s, "CAARMY01");
    let id = unit(&sim, &s, "E1");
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
        request(&mut sim, &s, pcv, "PCV_Deploy");
        let yard = unit(&sim, &s, "YACNST");
        let host = build(&mut sim, &s, yard, "NATBNK", 15, 11);
        for name in ["E1", "ROBO", "HTNK", "MTNK"] {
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
        let drive = engine_schema::StatusId(
            s.iter()
                .find(|x| x.kind == RuleKind::Status && x.name == "State_DrivingIn")
                .unwrap()
                .id,
        );
        let (driving, travel) = sim.observe_status_remaining(host, drive).unwrap();
        assert_eq!(travel, 24);
        assert_eq!(left - driving, 20);
        for elapsed in 0..90 {
            for (status, start) in [(blocked, left), (drive, driving)] {
                let remaining = sim.observe_status_remaining(host, status).map(|(n, _)| n);
                assert_eq!(
                    remaining,
                    start.checked_sub(elapsed).filter(|&n| n > 0),
                    "every update must advance one tick, elapsed {elapsed}"
                );
            }
            if sim.observe_status_remaining(host, blocked).is_some() {
                assert!(!sim.presentation_events().iter().any(|cue|matches!(cue,engine_sim::PresentationEvent::WeaponFired{source,..} if *source==host)));
            }
            fired|=sim.presentation_events().iter().any(|cue|matches!(cue,engine_sim::PresentationEvent::WeaponFired{source,ability,..} if *source==host && Some(*ability)==s.ability("120mm")));
            sim.step(&[]).unwrap();
        }
        assert!(fired, "{:?}", sim.weapon_diagnostics());
        assert!(sim.observe_status_remaining(host, blocked).is_none());
        assert_eq!(sim.seat_handle(host, 0), Some(id));
        request(&mut sim, &s, host, "Ability_ExitCarrier");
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
        sim.step(&[spawn(&s, PLAYER, "E1", 11, 10)]).unwrap();
        let id = sim
            .entities()
            .find(|&e| sim.template(e) == s.template("E1") && sim.position(e).is_some())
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
    // BFRT rotates its five ports on its shared clock, so the first full
    // volley lands after the bow enters range near frame 180.
    for _ in 0..300 {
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

#[test]
fn full_garrisons_rotate_every_port_under_concurrent_fire() {
    let (mut sim, s) = economy(5, 10000, &[]);
    let mut targets = Vec::new();
    let mut ports = std::collections::BTreeMap::new();
    for n in 0..12 {
        let x = 5 + (n % 4) * 13;
        let y = 5 + (n / 4) * 13;
        sim.step(&[spawn(&s, PLAYER, "CAARMY01", x, y)]).unwrap();
        let host = *find(&sim, &s, "CAARMY01").last().unwrap();
        for _ in 0..8 {
            sim.step(&[spawn(&s, PLAYER, "E1", x + 1, y + 2)]).unwrap();
            let passenger = sim
                .entities()
                .find(|&id| sim.template(id) == s.template("E1") && sim.position(id).is_some())
                .unwrap();
            embark(&mut sim, &s, passenger, host);
        }
        assert_eq!(sim.container_templates(host).count(), 8);
        ports.insert(host, 0u8);
        targets.push(Command::ForceAttack {
            house: PLAYER,
            entities: vec![host],
            target: AbilityTarget::Cell(CellCoord { x: x + 4, y }),
        });
    }
    sim.set_presentation_enabled(true);
    let mut shots = 0;
    let start = std::time::Instant::now();
    for i in 0..90 {
        sim.step(if i == 0 { &targets[..] } else { &[] }).unwrap();
        for event in sim.presentation_events() {
            if let engine_sim::PresentationEvent::WeaponFired {
                source,
                port: Some(index),
                ..
            } = event
            {
                *ports.get_mut(source).unwrap() |= 1u8 << index;
                shots += 1;
            }
        }
        assert!(sim.diagnostics().is_empty(), "{:?}", sim.diagnostics());
    }
    eprintln!(
        "12x8 garrison 90 ticks {shots} shots, elapsed={:?}",
        start.elapsed()
    );
    assert!(ports.values().all(|&v| v == 255), "{ports:?}");
}

#[test]
fn seat_motion_is_optional_typed_and_separate_from_the_fire_gate() {
    let compile = |flags: &str| {
        engine_schema::compile_ini(
            "rules.ini",
            &format!(
                "[Status:Transit]\nDuration=12\n[Status:Permanent]\n[Entity:Host]\nContainer.Capacity=1\n{flags}\n"
            ),
        )
    };
    assert!(compile("Container.FireBlockedBy=Transit").is_err());
    assert!(compile("Container.FireFromHost=yes\nContainer.FireBlockedBy=Unknown").is_err());
    for flags in [
        "",
        "Container.FireFromHost=yes\nContainer.FireBlockedBy=Transit",
    ] {
        let input = compile(flags).unwrap();
        let visual = |extra: &str| {
            engine_client::visuals::VisualConfig::compile(
                "visuals.ini",
                &format!(
                    "[Visual:Host]\nKind=SHP\nImage=h.shp\nPalette=u.pal\nVisibleSeat=128,128,64,64\n{extra}\n"
                ),
                &input.rules,
                &input.symbols,
            )
        };
        visual("").unwrap();
        visual(
            "VisibleSeat.Facing=65535\nVisibleSeat.EntryStatus=Transit\nVisibleSeat.ExitTicks=1",
        )
        .unwrap();
        for bad in [
            "Facing=65536",
            "ExitTicks=0",
            "EntryStatus=Unknown",
            "EntryStatus=Permanent",
        ] {
            assert!(visual(&format!("VisibleSeat.{bad}")).is_err(), "{bad}");
        }
    }
}
