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
        request(&mut sim, &s, base, "AMCV_Deploy");
        let yard = unit(&sim, &s, "GACNST");
        let soviet = fixture(&mut sim, &s, "SMCV", 39, 11);
        request(&mut sim, &s, soviet, "SMCV_Deploy");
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
            (yard, "AMRADR_Build", side == 0),
            (yard, "GAAIRC_Build", side != 0),
            (air, "BEAG_Train", side == 1),
            (air, "ORCA_Train", side != 1),
            (yard, "GTGCAN_Build", side == 2),
            (armory, "TNKD_Train", side == 3),
            (allied, "SNIPE_Train", side == 4),
            (heavy, "DTRUCK_Train", side == 5),
            (rival, "DESO_Train", side == 6),
            (rival, "TERROR_Train", side == 7),
            (heavy, "TTNK_Train", side == 8),
            (allied, "YADOG_Train", side == 9),
            (rival, "YDOG_Train", side == 9),
            (rival, "ADOG_Train", false), // even the test house must use the correct producer
        ] {
            let admit = sim
                .observe_production_denial(PLAYER, host, s.ability(skill).unwrap(), &mut 65536)
                .unwrap();
            let expected = ordinary || (side == 10 && skill != "ADOG_Train");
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
        let actor = order(&mut sim, &s, host, &format!("{product}_Train"), product);
        assert!(sim.spatial_pose(actor).is_some());

        // The prerequisite is held by the house. A compatible factory may
        // execute the order, but cannot substitute for the lost prerequisite.
        let (prerequisite, executor, skill) = match side {
            2 => (yard, unit(&sim, &s, "NACNST"), "GTGCAN_Build"),
            3 => (armory, heavy, "TNKD_Train"),
            4 => (allied, rival, "SNIPE_Train"),
            5 => (heavy, armory, "DTRUCK_Train"),
            6 => (rival, allied, "DESO_Train"),
            7 => (rival, allied, "TERROR_Train"),
            8 => (heavy, armory, "TTNK_Train"),
            _ => continue,
        };
        let ability = s.ability(skill).unwrap();
        let before = funds(&sim, &s);
        assert_eq!(
            sim.observe_production_admission(PLAYER, executor, ability, &mut 65_536),
            Ok(true),
            "{side} {skill} with the prerequisite"
        );
        request(&mut sim, &s, executor, skill);
        tick(&mut sim, 30);
        assert!(funds(&sim, &s) < before, "{skill} started");
        sim.step(&[Command::Despawn {
            entity: prerequisite,
        }])
        .unwrap();
        tick(&mut sim, 3);
        assert_eq!(
            sim.observe_production_admission(PLAYER, executor, ability, &mut 65_536),
            Ok(false),
            "{side} {skill} without the prerequisite"
        );
        assert_eq!(funds(&sim, &s), before, "{skill} refund");
        request(&mut sim, &s, executor, skill);
        tick(&mut sim, 10);
        assert!(sim.production_queue(executor).is_empty(), "{side} {skill}");
        assert_eq!(funds(&sim, &s), before);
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
            assert!(s.ability(&format!("{product}_Train")).is_some());
        }
        let mobile = fixture(&mut sim, &s, "PCV", 11, 11);
        request(&mut sim, &s, mobile, "PCV_Deploy");
        fixture(&mut sim, &s, "YAPOWR", 15, 10);
        let factory = fixture(&mut sim, &s, "YAWEAP", 10, 15);
        if side == 9 {
            request(&mut sim, &s, factory, "TELE_Train");
            assert!(sim.production_queue(factory).is_empty());
            assert_eq!(funds(&sim, &s), 15000);
        }
        let sensor = (side == 9).then(|| fixture(&mut sim, &s, "NAPSIS", 6, 10));
        order(&mut sim, &s, factory, "TELE_Train", "TELE");
        assert_eq!(funds(&sim, &s), 14000);
        if let Some(sensor) = sensor {
            request(&mut sim, &s, sensor, "Structure_Sell");
            let balance = funds(&sim, &s);
            request(&mut sim, &s, factory, "TELE_Train");
            assert!(sim.production_queue(factory).is_empty());
            assert_eq!(funds(&sim, &s), balance);
        }
    }
    let (mut sim, s) = economy(0, 15000, &[]);
    let mobile = fixture(&mut sim, &s, "AMCV", 11, 11);
    request(&mut sim, &s, mobile, "AMCV_Deploy");
    fixture(&mut sim, &s, "GAPOWR", 15, 10);
    let barracks = fixture(&mut sim, &s, "GAPILE", 5, 10);
    request(&mut sim, &s, barracks, "CLEG_Train");
    assert!(sim.production_queue(barracks).is_empty());
    fixture(&mut sim, &s, "GATECH", 10, 15);
    order(&mut sim, &s, barracks, "CLEG_Train", "CLEG");
    assert_eq!(funds(&sim, &s), 13500);
}

#[test]
fn landable_products_clear_the_factory_exit_and_can_be_boarded_at_rally() {
    let (mut sim, s) = economy(0, 5000, &[]);
    let base = fixture(&mut sim, &s, "AMCV", 11, 11);
    request(&mut sim, &s, base, "AMCV_Deploy");
    fixture(&mut sim, &s, "GAPOWR", 15, 10);
    let factory = fixture(&mut sim, &s, "GAWEAP", 10, 5);
    let rally = CellCoord { x: 16, y: 6 };
    sim.step(&[Command::SetRallyPoint {
        house: PLAYER,
        factories: vec![factory],
        target: rally,
    }])
    .unwrap();
    let craft = order(&mut sim, &s, factory, "SHAD_Train", "SHAD");
    assert!(sim.exit_tethered(craft));
    let mut flew = false;
    for _ in 0..180 {
        flew |= sim.spatial_pose(craft).unwrap().layer == engine_sim::Layer::Air;
        sim.step(&[]).unwrap();
    }
    let pose = sim.spatial_pose(craft).unwrap();
    assert!(flew);
    assert_eq!(pose.layer, engine_sim::Layer::Ground, "{pose:?}");
    assert_eq!(pose.position.cell_floor(), rally);
    let rider = fixture(&mut sim, &s, "E1", 17, 6);
    assert_eq!(
        sim.context_cast(PLAYER, rider, craft),
        s.ability("Ability_EmbarkCarrier")
    );
}

#[test]
fn chaos_pulse_changes_automatic_acquisition_without_transferring_control() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 9, 15000, &[]);
        let yard = fixture(&mut sim, &s, "PCV", 11, 11);
        request(&mut sim, &s, yard, "PCV_Deploy");
        fixture(&mut sim, &s, "YAPOWR", 15, 10);
        let factory = fixture(&mut sim, &s, "YAWEAP", 10, 15);
        let before = funds(&sim, &s);
        let rally = CellCoord { x: 16, y: 16 };
        sim.step(&[Command::SetRallyPoint {
            house: PLAYER,
            factories: vec![factory],
            target: rally,
        }])
        .unwrap();
        let drone = order(&mut sim, &s, factory, "CAOS_Train", "CAOS");
        assert_eq!(funds(&sim, &s), before - 1000);
        for _ in 0..160 {
            if !sim.exit_tethered(drone) && sim.position(drone).unwrap().cell_floor() == rally {
                break;
            }
            tick(&mut sim, 1);
        }
        assert!(!sim.exit_tethered(drone));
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
            affected(&sim, gun, "State_ConfusedHull"),
            "{:?}",
            sim.diagnostics()
        );
        assert!(affected(&sim, foot, "State_ConfusedFoot"));
        for e in [immune, own, drone] {
            assert!(
                !affected(&sim, e, "State_ConfusedHull")
                    && !affected(&sim, e, "State_ConfusedFoot")
            );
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
        assert!(affected(&sim, gun, "State_ConfusedHull"));
        tick(&mut sim, 1);
        assert!(!affected(&sim, gun, "State_ConfusedHull"));
        assert!(affected(&sim, foot, "State_ConfusedFoot"));
        tick(&mut sim, 300);
        assert!(!affected(&sim, foot, "State_ConfusedFoot"));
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
                s.counter("Specialist_Displacement").unwrap(),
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
        // A controlled lift needs a live guide. Cancel during sustained motion,
        // not on the first vertical step before any horizontal guidance.
        tick(&mut sim, 75);
        let airborne = sim.spatial_pose(target).unwrap();
        assert_eq!(
            sim.sustained_target(None, shooter).map(|p| p.1),
            Some(target),
            "start={start:?} pose={airborne:?} {:?}",
            sim.diagnostics()
        );
        assert!(
            airborne.z > start.z && airborne.position.x < start.position.x,
            "{airborne:?}"
        );
        sim.step(&[Command::Despawn { entity: shooter }]).unwrap();
        tick(&mut sim, 110);
        let end = sim.spatial_pose(target).unwrap();
        assert_eq!(end.z, start.z);
        assert!(
            end.position.x < start.position.x,
            "start={start:?}, air={airborne:?}, end={end:?}"
        );
        assert!(
            (end.position.cell_floor().x - airborne.position.cell_floor().x).abs() <= 1,
            "stop {airborne:?} end {end:?}"
        );
        assert_eq!(sim.owner(target), Some(PLAYER));
        request(&mut sim, &s, target, "AMCV_Deploy");
        let yard = unit(&sim, &s, "GACNST");
        let old = sim.health(yard).unwrap().0;
        let another = fixture(&mut sim, &s, "TELE", 10, 16);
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

/// A drop after a manual cancellation keeps its source, including when
/// the vehicle released above a soldier has to retry the ground lease.
#[test]
fn magnetic_release_lands_over_foot_units_and_crashes_on_a_hard_obstruction() {
    let paths = inputs();
    let xp = paths[0].symbols.counter("Rank_Experience").unwrap();
    for input in paths {
        for obstacle in ["ENGINEER", "SMCV"] {
            let (mut sim, s) = match_with(input.clone(), 9, 15000, &[]);
            // Losing the obstructing mobile construction vehicle must not
            // end the match and retire the shooter through the defeat rule.
            fixture(&mut sim, &s, "PCV", 30, 24);
            let source = fixture(&mut sim, &s, "TELE", 10, 10);
            assert_eq!(sim.counter(ScopeTarget::Entity(source), xp), Some(0));
            sim.step(&[spawn(&s, HouseId(1), "AMCV", 17, 10)]).unwrap();
            let cargo = sim
                .entities()
                .find(|&id| sim.template(id) == s.template("AMCV"))
                .unwrap();
            sim.step(&[Command::Attack {
                house: PLAYER,
                entities: vec![source],
                target: cargo,
            }])
            .unwrap();
            tick(&mut sim, 76);
            let pos = sim.spatial_pose(cargo).unwrap();
            assert_eq!(
                pos.layer,
                engine_sim::Layer::Air,
                "{pos:?} {:?}",
                sim.diagnostics()
            );
            // A client order must not turn the victim into the pilot of the lift.
            sim.step(&[
                Command::Move {
                    house: HouseId(1),
                    entities: vec![cargo],
                    target: CellCoord { x: 29, y: 13 },
                    append: false,
                },
                Command::Stop {
                    house: PLAYER,
                    entities: vec![source],
                },
            ])
            .unwrap();
            tick(&mut sim, 4);
            let pos = sim.spatial_pose(cargo).unwrap();
            assert_eq!(pos.layer, engine_sim::Layer::Air, "{pos:?}");
            let cell = pos.position.cell_floor();
            let unit = fixture(&mut sim, &s, obstacle, cell.x, cell.y);
            let health = sim.health(unit).unwrap().0;
            tick(&mut sim, 50);
            assert!(!sim.has_sustained(), "{:?}", sim.diagnostics());
            if obstacle == "ENGINEER" {
                assert!(
                    sim.spatial_pose(unit).is_none(),
                    "{:?} {:?}",
                    sim.spatial_pose(cargo),
                    sim.diagnostics()
                );
                let pose = sim.spatial_pose(cargo).unwrap();
                assert_eq!(pose.layer, engine_sim::Layer::Ground);
                assert_eq!(pose.position.cell_floor(), cell);
            } else {
                assert!(
                    sim.spatial_pose(cargo).is_none(),
                    "{:?} {:?}",
                    sim.spatial_pose(cargo),
                    sim.diagnostics()
                );
                assert!(sim.health(unit).is_none_or(|(hp, _)| hp < health));
                assert_eq!(
                    sim.counter(ScopeTarget::Entity(source), xp),
                    Some(3000),
                    "{:?} {:?}",
                    sim.diagnostics(),
                    sim.health(unit)
                );
            }
        }
    }
}

#[test]
fn magnetic_ingress_completes_automatically_at_a_vacant_cell_and_releases_on_the_first_frame() {
    for input in inputs() {
        for immediate in [true, false] {
            let (mut sim, s) = match_with(input.clone(), 9, 15000, &[]);
            let shooter = fixture(&mut sim, &s, "TELE", 10, 10);
            let cargo = fixture(&mut sim, &s, "AMCV", 17, 10);
            sim.step(&[Command::ForceAttack {
                house: PLAYER,
                entities: vec![shooter],
                target: AbilityTarget::Entity(cargo),
            }])
            .unwrap();
            for _ in 0..50 {
                if sim
                    .spatial_pose(cargo)
                    .is_some_and(|p| p.layer == engine_sim::Layer::Air)
                {
                    break;
                }
                tick(&mut sim, 1);
            }
            assert_eq!(
                sim.spatial_pose(cargo).unwrap().layer,
                engine_sim::Layer::Air
            );
            if immediate {
                sim.step(&[Command::Despawn { entity: shooter }]).unwrap();
            }
            tick(&mut sim, 160);
            let end = sim.spatial_pose(cargo).unwrap();
            assert_eq!(
                end.layer,
                engine_sim::Layer::Ground,
                "{end:?} {:?}",
                sim.diagnostics()
            );
            let cell = end.position.cell_floor();
            if immediate {
                assert_eq!(cell, CellCoord { x: 17, y: 10 })
            } else {
                assert_eq!((cell.x - 10).abs() + (cell.y - 10).abs(), 1, "{cell:?}");
            }
            assert!(!sim.has_sustained());
        }
    }
}

#[test]
fn confusion_rejects_orders_and_ignores_the_enemy_until_an_ally_arrives() {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(new_match),
        frame: 0,
    };
    let defender = HouseId(1);
    let ally = HouseId(2);
    m.step(&[
        spawn(&s, PLAYER, "CAOS", 12, 12),
        Command::SetAlliance {
            house: ally,
            alliance: 5,
        },
        spawn(&s, defender, "HTNK", 14, 12),
    ]);
    let drone = unit(&m.sims[0], &s, "CAOS");
    let get = |m: &Match, name: &str| {
        m.sims[0]
            .entities()
            .find(|&id| m.sims[0].template(id) == s.template(name))
            .unwrap()
    };
    let gun = get(&m, "HTNK");
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: drone.into(),
        ability: s.ability("ChaosAttack").unwrap(),
    }]);
    let can_drive = |m: &Match| {
        m.sims[0]
            .visibility_access(defender, gun, &mut 4096)
            .unwrap()
            .controllable
    };
    assert!(!can_drive(&m));
    let prey = spawn(&s, PLAYER, "AMCV", 15, 12);
    m.step(&[Command::Despawn { entity: drone }, prey]);
    let hostile = get(&m, "AMCV");
    let hp = m.sims[0].health(hostile).unwrap().0;
    m.step(&[Command::ForceAttack {
        house: defender,
        entities: vec![gun],
        target: AbilityTarget::Entity(hostile),
    }]);
    m.until(90);
    assert_eq!(m.sims[0].health(hostile).unwrap().0, hp);
    m.step(&[spawn(&s, ally, "SMCV", 17, 12)]);
    let friendly = get(&m, "SMCV");
    let hp_ally = m.sims[0].health(friendly).unwrap().0;
    m.until(170);
    assert!(m.sims[0].health(friendly).unwrap().0 < hp_ally);
    assert_eq!(m.sims[0].health(hostile).unwrap().0, hp);
    m.until(305);
    assert!(can_drive(&m));
    m.until(395);
    assert!(m.sims[0].health(hostile).unwrap().0 < hp);
}
