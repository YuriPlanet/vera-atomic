// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn fixture(sim: &mut Sim, s: &Symbols, kind: &str, x: i32, y: i32) -> EntityId {
    sim.step(&[spawn(s, PLAYER, kind, x, y)]).unwrap();
    let id = unit(sim, s, kind);
    if sim.is_blueprint_pending(id) == Some(true) {
        place(sim, s, id, x, y)
    }
    id
}

#[test]
fn national_orders_share_one_admission_with_captured_factories_and_the_test_side() {
    for side in 0..=10 {
        let (mut sim, s) = economy(side, 50000, &[]);
        let base = fixture(&mut sim, &s, "AMCV", 11, 11);
        request(&mut sim, &s, base, "Deploy");
        let yard = unit(&sim, &s, "GACNST");
        let soviet = fixture(&mut sim, &s, "SMCV", 39, 11);
        request(&mut sim, &s, soviet, "DeploySoviet");
        fixture(&mut sim, &s, "GAPOWR", 15, 10);
        fixture(&mut sim, &s, "GAREFN", 10, 15);
        let allied = fixture(&mut sim, &s, "GAPILE", 5, 10);
        let armory = fixture(&mut sim, &s, "GAWEAP", 10, 5);
        let rival = fixture(&mut sim, &s, "NAHAND", 35, 10);
        let heavy = fixture(&mut sim, &s, "NAWEAP", 38, 5);
        let air = fixture(
            &mut sim,
            &s,
            if side == 0 { "AMRADR" } else { "GAAIRC" },
            15,
            15,
        );
        fixture(&mut sim, &s, "NARADR", 43, 10);
        fixture(&mut sim, &s, "NANRCT", 38, 15);
        tick(&mut sim, 5);
        for (host, skill, ordinary) in [
            (yard, "BuildAMRADR", side == 0),
            (yard, "BuildGAAIRC", side != 0),
            (air, "TrainBEAG", side == 1),
            (air, "TrainORCA", side != 1),
            (yard, "BuildGTGCAN", side == 2),
            (armory, "TrainTNKD", side == 3),
            (allied, "TrainSNIPE", side == 4),
            (heavy, "TrainDTRUCK", side == 5),
            (rival, "TrainDESO", side == 6),
            (rival, "TrainTERROR", side == 7),
            (heavy, "TrainTTNK", side == 8),
            (allied, "TrainYADOG", side == 9),
            (rival, "TrainYDOG", side == 9),
            (rival, "TrainADOG", false), // even the test house must use the correct producer
        ] {
            let admit = sim
                .observe_production_denial(PLAYER, host, s.ability(skill).unwrap(), &mut 65536)
                .unwrap();
            let expected = ordinary || (side == 10 && skill != "TrainADOG");
            assert_eq!(admit.is_none(), expected, "{side} {skill} {admit:?}");
            if !expected {
                let before = funds(&sim, &s);
                request(&mut sim, &s, host, skill);
                assert!(sim.production_queue(host).is_empty(), "{side} {skill}");
                assert_eq!(funds(&sim, &s), before);
            }
        }
        let (host, product) = match side {
            0 | 1 => (air, if side == 0 { "ORCA" } else { "BEAG" }),
            2 => (allied, "GGI"),
            3 => (armory, "TNKD"),
            4 => (allied, "SNIPE"),
            5 => (heavy, "DTRUCK"),
            6 => (rival, "DESO"),
            7 => (rival, "TERROR"),
            8 => (heavy, "TTNK"),
            9 => (rival, "YDOG"),
            _ => (armory, "MGTK"),
        };
        let actor = order(&mut sim, &s, host, &format!("Train{product}"), product);
        assert!(sim.spatial_pose(actor).is_some());
    }
}

#[test]
fn advanced_orders_follow_actual_factory_and_live_prerequisites() {
    for side in [9, 10] {
        let (mut sim, s) = economy(side, 15000, &[]);
        assert!(
            !s.iter()
                .any(|entry| entry.kind == RuleKind::UiButton && entry.name.starts_with("Locked"))
        );
        for product in ["CLEG", "TELE", "CAOS"] {
            assert!(s.template(product).is_some());
            assert!(s.ability(&format!("Train{product}")).is_some());
        }
        let mobile = fixture(&mut sim, &s, "PCV", 11, 11);
        request(&mut sim, &s, mobile, "DeployYard");
        fixture(&mut sim, &s, "YAPOWR", 15, 10);
        let factory = fixture(&mut sim, &s, "YAWEAP", 10, 15);
        if side == 9 {
            request(&mut sim, &s, factory, "TrainTELE");
            assert!(sim.production_queue(factory).is_empty());
            assert_eq!(funds(&sim, &s), 15000);
        }
        let sensor = (side == 9).then(|| fixture(&mut sim, &s, "NAPSIS", 6, 10));
        order(&mut sim, &s, factory, "TrainTELE", "TELE");
        assert_eq!(funds(&sim, &s), 14000);
        if let Some(sensor) = sensor {
            request(&mut sim, &s, sensor, "SellBuilding");
            let balance = funds(&sim, &s);
            request(&mut sim, &s, factory, "TrainTELE");
            assert!(sim.production_queue(factory).is_empty());
            assert_eq!(funds(&sim, &s), balance);
        }
    }
    let (mut sim, s) = economy(0, 15000, &[]);
    let mobile = fixture(&mut sim, &s, "AMCV", 11, 11);
    request(&mut sim, &s, mobile, "Deploy");
    fixture(&mut sim, &s, "GAPOWR", 15, 10);
    let barracks = fixture(&mut sim, &s, "GAPILE", 5, 10);
    request(&mut sim, &s, barracks, "TrainCLEG");
    assert!(sim.production_queue(barracks).is_empty());
    fixture(&mut sim, &s, "GATECH", 10, 15);
    order(&mut sim, &s, barracks, "TrainCLEG", "CLEG");
    assert_eq!(funds(&sim, &s), 13500);
}

#[test]
fn landable_products_clear_the_factory_exit_and_can_be_boarded_at_rally() {
    let (mut sim, s) = economy(0, 5000, &[]);
    let base = fixture(&mut sim, &s, "AMCV", 11, 11);
    request(&mut sim, &s, base, "Deploy");
    fixture(&mut sim, &s, "GAPOWR", 15, 10);
    let factory = fixture(&mut sim, &s, "GAWEAP", 10, 5);
    let rally = CellCoord { x: 16, y: 6 };
    let craft = order(&mut sim, &s, factory, "TrainSHAD", "SHAD");
    let mut flew = false;
    for _ in 0..100 {
        flew |= sim.spatial_pose(craft).unwrap().layer == engine_sim::Layer::Air;
        sim.step(&[]).unwrap();
    }
    let pose = sim.spatial_pose(craft).unwrap();
    assert!(flew);
    assert_eq!(pose.layer, engine_sim::Layer::Ground, "{pose:?}");
    assert_eq!(pose.position.cell_floor(), rally);
    let rider = fixture(&mut sim, &s, "GI", 17, 6);
    assert_eq!(
        sim.context_cast(PLAYER, rider, craft),
        s.ability("EmbarkCarrier")
    );
}

#[test]
fn chaos_pulse_changes_automatic_acquisition_without_transferring_control() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 9, 15000, &[]);
        let yard = fixture(&mut sim, &s, "PCV", 11, 11);
        request(&mut sim, &s, yard, "DeployYard");
        fixture(&mut sim, &s, "YAPOWR", 15, 10);
        let factory = fixture(&mut sim, &s, "YAWEAP", 10, 15);
        let before = funds(&sim, &s);
        let drone = order(&mut sim, &s, factory, "TrainCAOS", "CAOS");
        assert_eq!(funds(&sim, &s), before - 1000);
        tick(&mut sim, 80);
        let pos = sim.position(drone).unwrap().cell_floor();
        let victim = HouseId(1);
        sim.step(&[
            spawn(&s, victim, "HTNK", pos.x + 2, pos.y),
            spawn(&s, victim, "AMCV", pos.x + 3, pos.y),
            spawn(&s, victim, "ENGINEER", pos.x, pos.y + 2),
            spawn(&s, victim, "CAOS", pos.x + 1, pos.y + 1),
            spawn(&s, PLAYER, "SENGINEER", pos.x - 1, pos.y + 1),
        ])
        .unwrap();
        let other = |name: &str| {
            sim.entities()
                .find(|&e| sim.template(e) == s.template(name) && sim.owner(e) == Some(victim))
                .unwrap()
        };
        let (gun, truck, foot, immune) = (
            other("HTNK"),
            other("AMCV"),
            other("ENGINEER"),
            other("CAOS"),
        );
        let own = unit(&sim, &s, "SENGINEER");
        let hp = sim.health(truck).unwrap().0;
        let affected = |sim: &Sim, e, kind: &str| {
            sim.active_statuses(e).any(|id| {
                s.iter()
                    .any(|def| def.kind == RuleKind::Status && def.name == kind && def.id == id.0)
            })
        };
        request(&mut sim, &s, drone, "ChaosAttack");
        assert!(
            affected(&sim, gun, "ConfusedHull"),
            "{:?}",
            sim.diagnostics()
        );
        assert!(affected(&sim, foot, "ConfusedFoot"));
        for e in [immune, own, drone] {
            assert!(!affected(&sim, e, "ConfusedHull") && !affected(&sim, e, "ConfusedFoot"));
        }
        sim.step(&[
            Command::Despawn { entity: drone },
            Command::Despawn { entity: own },
            Command::Despawn { entity: immune },
        ])
        .unwrap();
        tick(&mut sim, 80);
        assert_eq!(sim.owner(gun), Some(victim));
        assert!(
            sim.health(truck).unwrap().0 < hp,
            "must engage a friendly without a force order"
        );
        tick(&mut sim, 218);
        assert!(affected(&sim, gun, "ConfusedHull"));
        tick(&mut sim, 1);
        assert!(!affected(&sim, gun, "ConfusedHull"));
        assert!(affected(&sim, foot, "ConfusedFoot"));
        tick(&mut sim, 300);
        assert!(!affected(&sim, foot, "ConfusedFoot"));
    }
}

#[test]
fn temporal_contributors_stack_and_only_the_last_departure_releases_the_target() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 0, 15000, &[]);
        sim.step(&[
            spawn(&s, PLAYER, "CLEG", 10, 10),
            spawn(&s, PLAYER, "CLEG", 11, 10),
            spawn(&s, HouseId(1), "ENGINEER", 12, 10),
        ])
        .unwrap();
        let victims = |sim: &Sim| {
            sim.entities()
                .find(|&id| sim.template(id) == s.template("ENGINEER"))
        };
        let target = victims(&sim).unwrap();
        let shooters = find(&sim, &s, "CLEG");
        let progress = |sim: &Sim| {
            sim.counter(
                ScopeTarget::Entity(target),
                s.counter("Displacement").unwrap(),
            )
            .unwrap()
        };
        tick(&mut sim, 4);
        let start = progress(&sim);
        assert!(start > 0, "no acquire: {:?}", sim.diagnostics());
        tick(&mut sim, 2);
        assert_eq!(progress(&sim), start + 32);
        sim.step(&[Command::Despawn {
            entity: shooters[0],
        }])
        .unwrap();
        assert_eq!(progress(&sim), start + 40);
        sim.step(&[Command::Despawn {
            entity: shooters[1],
        }])
        .unwrap();
        tick(&mut sim, 3);
        assert_eq!(progress(&sim), 0);
        let (hp, max) = sim.health(target).unwrap();
        assert_eq!(hp, max);
        sim.step(&[
            spawn(&s, PLAYER, "CLEG", 10, 10),
            spawn(&s, PLAYER, "CLEG", 11, 10),
        ])
        .unwrap();
        for _ in 0..150 {
            let old = progress(&sim);
            tick(&mut sim, 1);
            if victims(&sim).is_none() {
                assert!(old < max * 10 && old + 16 >= max * 10);
                break;
            }
        }
        assert!(victims(&sim).is_none(), "{:?}", sim.diagnostics());
    }
}

#[test]
fn magnetic_orders_require_a_command_and_move_an_actual_hull() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 9, 15000, &[]);
        let shooter = fixture(&mut sim, &s, "TELE", 10, 10);
        let target = fixture(&mut sim, &s, "AMCV", 17, 10);
        let start = sim.spatial_pose(target).unwrap();
        tick(&mut sim, 35);
        assert_eq!(sim.spatial_pose(target), Some(start));
        let attack = |target| Command::ForceAttack {
            house: PLAYER,
            entities: vec![shooter],
            target: AbilityTarget::Entity(target),
        };
        sim.step(&[attack(target)]).unwrap();
        let mut lifted = false;
        for _ in 0..60 {
            tick(&mut sim, 1);
            if sim.spatial_pose(target).unwrap().z > start.z {
                lifted = true;
                break;
            }
        }
        assert!(lifted, "{:?}", sim.diagnostics());
        sim.step(&[Command::Despawn { entity: shooter }]).unwrap();
        tick(&mut sim, 40);
        let end = sim.spatial_pose(target).unwrap();
        assert_eq!(end.z, start.z);
        assert!(end.position.x < start.position.x);
        assert_eq!(sim.owner(target), Some(PLAYER));
        request(&mut sim, &s, target, "Deploy");
        let yard = unit(&sim, &s, "GACNST");
        let old = sim.health(yard).unwrap().0;
        let another = fixture(&mut sim, &s, "TELE", 10, 10);
        sim.step(&[Command::ForceAttack {
            house: PLAYER,
            entities: vec![another],
            target: AbilityTarget::Entity(yard),
        }])
        .unwrap();
        tick(&mut sim, 65);
        assert_eq!(
            sim.health(yard).unwrap().0,
            old - 80,
            "{:?}",
            sim.diagnostics()
        );
    }
}
