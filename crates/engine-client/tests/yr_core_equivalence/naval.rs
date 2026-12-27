// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[path = "naval/grip.rs"]
mod grip;
#[path = "naval/parasites.rs"]
mod parasites;
#[path = "naval/sonar.rs"]
mod sonar;
#[path = "naval/waves.rs"]
mod waves;
fn coast(side: u32) -> (Sim, Symbols) {
    let source = RuleSources::read(&pack().join("rules.ini")).unwrap();
    let input = compile_layers(&source.layers().collect::<Vec<_>>()).unwrap();
    coast_input(side, input)
}
pub(super) fn coast_input(side: u32, input: Compilation) -> (Sim, Symbols) {
    let cells = (0..56)
        .flat_map(|y| {
            (0..40).map(move |x| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        ramp: 0,
                        land_type: if x >= 20 { 3 } else { 0 },
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    let mut sim = Sim::try_new_on_map(
        input.rules,
        vec![
            HouseSetup { side, alliance: 0 },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(PLAYER),
        counter: input.symbols.counter("Money").unwrap(),
        delta: 20000,
    }])
    .unwrap();
    (sim, input.symbols)
}

#[test]
fn naval_real_yards_reject_remote_coast_and_launch_onto_water() {
    for (side, mcv, deploy, yard, plant, refinery, dock, boat, warship) in [
        (
            0, "AMCV", "Deploy", "GACNST", "GAPOWR", "GAREFN", "GAYARD", "LCRF", "DEST",
        ),
        (
            5,
            "SMCV",
            "DeploySoviet",
            "NACNST",
            "NAPOWR",
            "NAREFN",
            "NAYARD",
            "SAPC",
            "HYD",
        ),
    ] {
        let (mut sim, s) = coast(side);
        sim.step(&[spawn(&s, PLAYER, mcv, 11, 11)]).unwrap();
        let mobile = unit(&sim, &s, mcv);
        request(&mut sim, &s, mobile, deploy);
        let base = unit(&sim, &s, yard);
        build(&mut sim, &s, base, plant, 15, 10);
        build(&mut sim, &s, base, refinery, 11, 15);
        let plan = order(&mut sim, &s, base, &format!("Build{dock}"), dock);
        for (x, y, valid) in [(20, 44, false), (22, 10, false), (20, 10, true)] {
            assert_eq!(
                sim.preview_blueprint_at(PLAYER, plan, CellCoord { x, y })
                    .unwrap()
                    .valid,
                valid,
                "{dock} {x},{y}"
            );
        }
        place(&mut sim, &s, plan, 20, 10);
        if side == 5 {
            sim.step(&[spawn(&s, PLAYER, "NARADR", 6, 10)]).unwrap();
            let radar = unit(&sim, &s, "NARADR");
            place(&mut sim, &s, radar, 6, 10);
        }
        for product in [boat, warship] {
            let ship = order(&mut sim, &s, plan, &format!("Train{product}"), product);
            assert!(sim.spatial_pose(ship).unwrap().position.cell_floor().x >= 20);
        }
    }
}

pub(super) fn embark(sim: &mut Sim, s: &Symbols, passenger: EntityId, host: EntityId) {
    request(sim, s, passenger, "EmbarkCarrier");
    if let Some(cast) = sim.cast_sessions(passenger).first().map(|v| v.id) {
        let _ = sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: PLAYER,
            caster: passenger.into(),
            cast,
            target: AbilityTarget::Entity(host),
        }]);
    }
    tick(sim, 4);
}

#[test]
fn naval_real_tanks_use_three_slots_and_cannot_board_small_holds() {
    for (tank, craft) in [("GTNK", "LCRF"), ("HTNK", "SAPC")] {
        let (mut sim, s) = coast(0);
        sim.step(&[spawn(&s, PLAYER, craft, 18, 12)]).unwrap();
        let carrier = unit(&sim, &s, craft);
        for (n, (x, y)) in [(17, 11), (17, 12), (17, 13), (18, 13), (18, 11)]
            .into_iter()
            .enumerate()
        {
            let prev = find(&sim, &s, tank);
            sim.step(&[spawn(&s, PLAYER, tank, x, y)]).unwrap();
            let passenger = find(&sim, &s, tank)
                .into_iter()
                .find(|e| !prev.contains(e))
                .unwrap();
            assert!(!sim.has_tag(
                ScopeTarget::Entity(passenger),
                s.tag("FootPassenger").unwrap()
            ));
            embark(&mut sim, &s, passenger, carrier);
            assert_eq!(sim.container_slots(carrier).count(), (n + 1).min(4) * 3);
            assert_eq!(sim.spatial_pose(passenger).is_some(), n == 4);
        }
        request(&mut sim, &s, carrier, "ExitCarrier");
        tick(&mut sim, 3);
        assert_eq!(sim.container_slots(carrier).count(), 0);
    }
    for host in ["BFRT", "SHAD"] {
        let (mut sim, s) = coast(0);
        sim.step(&[
            spawn(&s, PLAYER, host, 10, 10),
            spawn(&s, PLAYER, "GTNK", 9, 10),
        ])
        .unwrap();
        let carrier = unit(&sim, &s, host);
        let tank = unit(&sim, &s, "GTNK");
        assert_eq!(sim.context_cast(PLAYER, tank, carrier), None);
        embark(&mut sim, &s, tank, carrier);
        assert_eq!(sim.container_slots(carrier).count(), 0);
        assert!(sim.spatial_pose(tank).is_some());
    }
}

#[test]
fn naval_ships_fire_the_expected_round_and_damage_surface_or_air_targets() {
    for (side, ship, victim, round) in [
        (0, "DEST", "SAPC", "RoundDESTPrimary"),
        (5, "HYD", "LCRF", "RoundHYDPrimary"),
        (5, "HYD", "ZEP", "RoundHYDSecondary"),
        (0, "AEGIS", "ZEP", "RoundAEGISPrimary"),
    ] {
        let (mut sim, s) = coast(side);
        sim.step(&[spawn(&s, HouseId(1), victim, 26, 12)]).unwrap();
        let target = sim
            .entities()
            .find(|&e| sim.template(e) == s.template(victim) && sim.owner(e) == Some(HouseId(1)))
            .expect("enemy spawned");
        let hp = sim.health(target).unwrap().0;
        sim.step(&[spawn(&s, PLAYER, ship, 22, 12)]).unwrap();
        let mut launched = false;
        for _ in 0..150 {
            launched |= !find(&sim, &s, round).is_empty();
            if sim.health(target).is_none_or(|(now, _)| now < hp) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert!(launched, "{ship} should fire {round} at {victim}");
        assert!(
            sim.health(target).is_none_or(|(now, _)| now < hp),
            "{round} did not damage {victim}: {:?}",
            sim.diagnostics()
        );
    }
}

// Go through the player-facing production path. Directly spawning the product
// cannot detect buttons whose ability was never attached to the actual factory.
#[test]
fn shipyard_access_requires_the_real_factory_and_radar_or_lab() {
    for (side, vehicle, deploy, yard, plant, dock, ship, prerequisite) in [
        (
            0, "AMCV", "Deploy", "GACNST", "GAPOWR", "GAYARD", "AEGIS", "AMRADR",
        ),
        (
            5,
            "SMCV",
            "DeploySoviet",
            "NACNST",
            "NAPOWR",
            "NAYARD",
            "DRED",
            "NATECH",
        ),
        (
            9,
            "PCV",
            "DeployYard",
            "YACNST",
            "YAPOWR",
            "YAYARD",
            "YHVR",
            "",
        ),
    ] {
        for opt_in in [false, true] {
            let (mut sim, s) = if opt_in {
                coast_input(side, switchable_factories())
            } else {
                coast(side)
            };
            sim.step(&[spawn(&s, PLAYER, vehicle, 11, 11)]).unwrap();
            let mobile = unit(&sim, &s, vehicle);
            request(&mut sim, &s, mobile, deploy);
            let base = unit(&sim, &s, yard);
            build(&mut sim, &s, base, plant, 15, 10);
            // SMIN provides PROC in mobile form, including for a captured yard.
            sim.step(&[spawn(&s, PLAYER, "SMIN", 4, 6)]).unwrap();
            let plan = build(&mut sim, &s, base, dock, 20, 10);
            let action = format!("Train{ship}");
            if !prerequisite.is_empty() {
                let cash = funds(&sim, &s);
                request(&mut sim, &s, plan, &action);
                assert!(sim.production_queue(plan).is_empty());
                assert_eq!(funds(&sim, &s), cash);
                sim.step(&[spawn(&s, PLAYER, prerequisite, 6, 10)]).unwrap();
                let tech = unit(&sim, &s, prerequisite);
                place(&mut sim, &s, tech, 6, 10);
            }
            // Switching off must stop an accepted order until power is restored.
            request(&mut sim, &s, plan, &action);
            assert!(!sim.production_queue(plan).is_empty(), "{ship}");
            request(&mut sim, &s, plan, "TogglePower");
            assert_eq!(
                sim.has_tag(ScopeTarget::Entity(plan), s.tag("PowerOff").unwrap()),
                opt_in
            );
            if opt_in {
                tick(&mut sim, 1300);
                assert!(find(&sim, &s, ship).is_empty());
                assert_eq!(sim.production_queue(plan).len(), 1);
                request(&mut sim, &s, plan, "TogglePower");
            }
            for _ in 0..5000 {
                sim.step(&[]).unwrap();
                if !find(&sim, &s, ship).is_empty() {
                    break;
                }
            }
            let hull = unit(&sim, &s, ship);
            assert!(sim.spatial_pose(hull).unwrap().position.cell_floor().x >= 20);
        }
    }
}

#[test]
fn soviet_radar_unlocks_both_land_orders_at_the_correct_factories() {
    for (factory, product) in [("NAHAND", "IVAN"), ("NAWEAP", "V3")] {
        let (mut sim, s) = coast(5);
        sim.step(&[spawn(&s, PLAYER, "SMCV", 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, "SMCV");
        request(&mut sim, &s, mcv, "DeploySoviet");
        let base = unit(&sim, &s, "NACNST");
        build(&mut sim, &s, base, "NAPOWR", 15, 10);
        sim.step(&[spawn(&s, PLAYER, factory, 11, 15)]).unwrap();
        let host = unit(&sim, &s, factory);
        place(&mut sim, &s, host, 11, 15);
        let action = format!("Train{product}");
        request(&mut sim, &s, host, &action);
        assert!(sim.production_queue(host).is_empty());
        sim.step(&[spawn(&s, PLAYER, "NARADR", 6, 10)]).unwrap();
        let tech = unit(&sim, &s, "NARADR");
        place(&mut sim, &s, tech, 6, 10);
        order(&mut sim, &s, host, &action, product);
    }
}

#[test]
fn dreadnought_uses_the_carried_missile_damage_not_the_launchers() {
    let (mut sim, s) = coast(5);
    sim.step(&[
        spawn(&s, HouseId(1), "SAPC", 35, 12),
        spawn(&s, PLAYER, "LCRF", 31, 12),
        spawn(&s, PLAYER, "DRED", 22, 12),
    ])
    .unwrap();
    let target = sim
        .entities()
        .find(|&id| sim.owner(id) == Some(HouseId(1)))
        .unwrap();
    let hp = sim.health(target).unwrap().0;
    sim.step(&[Command::ForceAttack {
        house: PLAYER,
        entities: vec![unit(&sim, &s, "DRED")],
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    // Includes pause, tilt and acceleration before impact.
    for _ in 0..300 {
        sim.step(&[]).unwrap();
        let now = sim.health(target).map_or(0, |v| v.0);
        if now < hp {
            // 80% is represented below 0.8 in fixed point; damage truncates.
            assert_eq!(hp - now, 239);
            return;
        }
    }
    panic!("no missile impact");
}

#[test]
fn timed_charge_detonates_once_on_a_non_demo_target() {
    for bomber in ["IVAN", "CIVAN"] {
        check_fuse(bomber);
    }
}

fn check_fuse(bomber: &str) {
    let (mut sim, s) = coast(5);
    sim.step(&[
        spawn(&s, PLAYER, bomber, 8, 9),
        spawn(&s, HouseId(1), "AMCV", 10, 9),
    ])
    .unwrap();
    let caster = unit(&sim, &s, bomber);
    let victim = sim
        .entities()
        .find(|&id| sim.owner(id) == Some(HouseId(1)))
        .unwrap();
    request(&mut sim, &s, caster, "IVANBomber");
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: caster.into(),
        cast: sim.cast_sessions(caster)[0].id,
        target: AbilityTarget::Entity(victim),
    }])
    .unwrap();
    let bomb = engine_schema::StatusId(
        s.iter()
            .find(|x| x.kind == RuleKind::Status && x.name == "IvanBomb")
            .unwrap()
            .id,
    );
    let armed = |sim: &Sim| sim.active_statuses(victim).any(|id| id == bomb);
    for _ in 0..90 {
        if armed(&sim) {
            break;
        }
        tick(&mut sim, 1);
    }
    assert!(armed(&sim));
    let hp = sim.health(victim).unwrap().0;
    tick(&mut sim, 449);
    assert_eq!(sim.health(victim).unwrap().0, hp);
    tick(&mut sim, 1);
    assert!(!armed(&sim));
    let after = sim.health(victim).unwrap().0;
    assert_eq!(hp - after, 450);
    tick(&mut sim, 451);
    assert_eq!(sim.health(victim).unwrap().0, after);
}

#[test]
fn landable_transport_embarks_takes_off_and_unloads_on_all_three_paths() {
    let inputs = inputs();
    let s = inputs[0].symbols.clone();
    let mut m = Match {
        sims: inputs.map(new_match),
        frame: 0,
    };
    m.sims[1].set_presentation_enabled(true);
    m.step(&[
        spawn(&s, PLAYER, "SHAD", 10, 10),
        spawn(&s, PLAYER, "GI", 9, 10),
    ]);
    let host = unit(&m.sims[0], &s, "SHAD");
    let rider = unit(&m.sims[0], &s, "GI");
    let issue = |caster: engine_sim::EntityId, name| Command::RequestAbility {
        house: PLAYER,
        caster: caster.into(),
        ability: s.ability(name).unwrap(),
    };
    assert!(m.sims[0].uses_flight_orders(host));
    assert_eq!(
        m.sims[0].context_cast(PLAYER, rider, host),
        s.ability("EmbarkCarrier")
    );
    m.step(&[issue(rider, "EmbarkCarrier")]);
    m.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: rider.into(),
        cast: m.sims[0].cast_sessions(rider)[0].id,
        target: AbilityTarget::Entity(host),
    }]);
    m.until(8);
    assert_eq!(m.sims[0].container_slots(host).count(), 1);
    for x in [14, 10] {
        let target = CellCoord { x, y: 10 };
        m.step(&[Command::Move {
            house: PLAYER,
            entities: vec![host],
            target,
            append: false,
        }]);
        m.until(m.frame + 3);
        assert_eq!(
            m.sims[0].spatial_pose(host).unwrap().layer,
            engine_sim::Layer::Air
        );
        m.step(&[issue(host, "ExitCarrier")]);
        m.until(m.frame + 120);
        assert!(m.sims[0].spatial_pose(rider).is_none());
        let pose = m.sims[0].spatial_pose(host).unwrap();
        assert_eq!(pose.position.cell_floor(), target);
        assert_eq!(pose.layer, engine_sim::Layer::Ground);
    }
    m.step(&[issue(host, "ExitCarrier")]);
    m.until(m.frame + 3);
    assert_eq!(m.sims[0].container_slots(host).count(), 0);
    assert!(m.sims[0].spatial_pose(rider).is_some());
}

#[test]
fn power_loss_only_sinks_unsupported_ground_occupants() {
    let (mut sim, s) = coast(10);
    sim.step(&[spawn(&s, PLAYER, "AMCV", 11, 11)]).unwrap();
    let mobile = unit(&sim, &s, "AMCV");
    request(&mut sim, &s, mobile, "Deploy");
    let base = unit(&sim, &s, "GACNST");
    let plant = build(&mut sim, &s, base, "GAPOWR", 15, 10);
    build(&mut sim, &s, base, "GAROBO", 11, 15);
    sim.step(&[spawn(&s, PLAYER, "ROBO", 23, 30)]).unwrap();
    let afloat = unit(&sim, &s, "ROBO");
    sim.step(&[
        spawn(&s, PLAYER, "ROBO", 12, 30),
        spawn(&s, PLAYER, "LCRF", 22, 20),
        spawn(&s, PLAYER, "SAPC", 25, 20),
        spawn(&s, PLAYER, "YHVR", 28, 20),
    ])
    .unwrap();
    tick(&mut sim, 10);
    assert!(sim.health(afloat).is_some());
    request(&mut sim, &s, plant, "SellBuilding");
    tick(&mut sim, 10);
    assert!(sim.health(afloat).is_none());
    for name in ["ROBO", "LCRF", "SAPC", "YHVR"] {
        let id = unit(&sim, &s, name);
        assert!(sim.position(id).is_some(), "{name}");
    }
}

#[test]
fn launcher_slots_recycle_independently_in_all_rule_inputs() {
    for (name, shot, x, hold, reload, count) in [
        ("V3", "RoundV3Primary", 3, 60, 400, 1),
        ("DRED", "RoundDREDPrimary", 22, 80, 80, 2),
    ] {
        let packs = inputs();
        let s = packs[0].symbols.clone();
        let mut m = Match {
            sims: packs.map(|pack| coast_input(5, pack).0),
            frame: 0,
        };
        m.sims[1].set_presentation_enabled(true);
        m.step(&[spawn(&s, PLAYER, name, x, 12)]);
        let host = unit(&m.sims[0], &s, name);
        let order = Command::ForceAttack {
            house: PLAYER,
            entities: vec![host],
            target: AbilityTarget::Cell(CellCoord { x: x + 12, y: 12 }),
        };
        m.step(&[order]);
        let mut seen = Vec::new();
        let mut fired = Vec::new();
        let mut peak = 0;
        for _ in 0..(hold + reload) * 3 {
            for id in m.sims[0]
                .entities()
                .filter(|&id| m.sims[0].template(id) == s.template(shot))
            {
                let pose = m.sims[0].spatial_pose(id).unwrap();
                if !seen.contains(&id) {
                    seen.push(id);
                    fired.push((m.frame, pose.position.y.to_bits()));
                }
                peak = peak.max(pose.z.to_bits());
            }
            if fired.len() == count * 3 {
                break;
            }
            m.step(&[]);
        }
        eprintln!("{name}: {fired:?}, peak {peak}");
        assert_eq!(fired.len(), count * 3, "{name} {fired:?}");
        assert!(peak >= 3 << 32);
        for cycle in fired.chunks_exact(count) {
            if count == 2 {
                assert_eq!(cycle[1].0 - cycle[0].0, 9);
                assert_eq!(cycle[1].1 - cycle[0].1, 86_i64 << 24);
                assert_eq!(cycle[0].1 + cycle[1].1, 25_i64 << 32);
            }
        }
        for i in count..fired.len() {
            assert_eq!(
                fired[i].0 - fired[i - count].0,
                hold + reload,
                "{name} {fired:?}"
            );
        }
    }
}

#[test]
fn real_air_defenses_intercept_only_released_rounds() {
    for (launcher, round, defense, x, hold, delay) in [
        ("DRED", "RoundDREDPrimary", "AEGIS", 22, 80, 9),
        ("V3", "RoundV3Primary", "HTK", 3, 60, 0),
    ] {
        let packs = inputs();
        let s = packs[0].symbols.clone();
        let mut m = Match {
            sims: packs.map(|pack| coast_input(5, pack).0),
            frame: 0,
        };
        m.sims[2].set_presentation_enabled(true);
        m.step(&[spawn(&s, PLAYER, launcher, x, 12)]);
        let host = unit(&m.sims[0], &s, launcher);
        m.step(&[Command::ForceAttack {
            house: PLAYER,
            entities: vec![host],
            target: AbilityTarget::Cell(CellCoord { x: x + 13, y: 12 }),
        }]);
        let projectile = unit(&m.sims[0], &s, round);
        let victim = if x == 22 { "SAPC" } else { "AMCV" };
        let enemy = HouseId(1);
        m.step(&[
            spawn(&s, enemy, defense, x + 7, 10),
            spawn(&s, enemy, defense, x + 7, 14),
            spawn(&s, enemy, victim, x + 13, 12),
        ]);
        let target = m.sims[0]
            .entities()
            .find(|&id| m.sims[0].template(id) == s.template(victim))
            .unwrap();
        let hp = m.sims[0].health(target);
        m.until(hold);
        assert_eq!(m.sims[0].health(projectile), Some((50, 50)));
        let ids = m.sims[0]
            .entities()
            .filter(|&id| m.sims[0].template(id) == s.template(round))
            .collect::<Vec<_>>();
        assert_eq!(ids.len(), if delay == 0 { 1 } else { 2 });
        let mut destroyed = Vec::new();
        while m.frame < 300 {
            if m.frame == hold + delay + 3 {
                m.step(&[Command::Despawn { entity: host }]);
            } else {
                m.step(&[]);
            }
            for event in m.sims[2].presentation_events() {
                match event {
                    engine_sim::PresentationEvent::EntityDestroyed {
                        entity,
                        warhead: Some(_),
                        ..
                    } if ids.contains(entity) => destroyed.push(*entity),
                    engine_sim::PresentationEvent::ProjectileArrived { projectile, .. }
                        if ids.contains(projectile) =>
                    {
                        panic!("intercepted round also arrived")
                    }
                    _ => {}
                }
            }
            if m.frame == hold + delay + 70 {
                assert!(ids.iter().all(|id| m.sims[0].health(*id).is_none()));
            }
        }
        assert_eq!(destroyed.len(), ids.len(), "{defense}");
        for id in ids {
            assert!(
                destroyed.contains(&id),
                "{defense} {:?} {:?}",
                m.sims[0].health(id),
                m.sims[0].spatial_pose(id)
            );
        }
        assert_eq!(m.sims[0].health(target), hp, "{defense}");
    }
}

#[test]
fn ground_only_weapons_cannot_force_an_airborne_round() {
    let (mut sim, s) = coast(5);
    sim.set_presentation_enabled(true);
    sim.step(&[spawn(&s, PLAYER, "V3", 3, 12)]).unwrap();
    let host = unit(&sim, &s, "V3");
    sim.step(&[Command::ForceAttack {
        house: PLAYER,
        entities: vec![host],
        target: AbilityTarget::Cell(CellCoord { x: 16, y: 12 }),
    }])
    .unwrap();
    let round = unit(&sim, &s, "RoundV3Primary");
    for _ in 0..61 {
        sim.step(&[]).unwrap();
    }
    sim.step(&[
        Command::Despawn { entity: host },
        spawn(&s, HouseId(1), "HTNK", 5, 11),
    ])
    .unwrap();
    let tank = sim
        .entities()
        .find(|&id| sim.owner(id) == Some(HouseId(1)))
        .unwrap();
    sim.step(&[Command::ForceAttack {
        house: HouseId(1),
        entities: vec![tank],
        target: AbilityTarget::Entity(round),
    }])
    .unwrap();
    for _ in 0..16 {
        assert!(!sim.presentation_events().iter().any(
            |ev| matches!(ev,engine_sim::PresentationEvent::WeaponFired{source,..} if *source==tank)
        ));
        assert_eq!(sim.health(round), Some((50, 50)));
        sim.step(&[]).unwrap();
    }
}

#[test]
fn elite_launch_holds_visible_pitch_then_releases_exactly_once_per_slot() {
    for (name, shot, x, delay, pause, slots) in [
        ("V3", "RoundV3PrimaryElite", 3, 60, 0, 1),
        ("DRED", "RoundDREDPrimaryElite", 22, 80, 20, 2),
    ] {
        let packs = inputs();
        let s = packs[0].symbols.clone();
        let mut m = Match {
            sims: packs.map(|p| coast_input(5, p).0),
            frame: 0,
        };
        m.sims[1].set_presentation_enabled(true);
        m.step(&[spawn(&s, PLAYER, name, x, 12)]);
        let host = unit(&m.sims[0], &s, name);
        m.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(host),
            counter: s.counter("CombatXP").unwrap(),
            delta: 20000,
        }]);
        assert!(m.sims[0].has_tag(ScopeTarget::Entity(host), s.tag("Elite").unwrap()));
        m.step(&[Command::ForceAttack {
            house: PLAYER,
            entities: vec![host],
            target: AbilityTarget::Cell(CellCoord { x: x + 12, y: 12 }),
        }]);
        let first = unit(&m.sims[0], &s, shot);
        let mut launched = Vec::new();
        let mut pitch = 0;
        for tick in 0..delay + 12 {
            if let Some([_, _, z]) = m.sims[0].held_direction(first) {
                assert!(z >= pitch);
                if tick < pause {
                    assert_eq!(z, 0);
                }
                pitch = z;
            }
            for ev in m.sims[1].presentation_events() {
                if let engine_sim::PresentationEvent::ProjectileLaunched {
                    projectile,
                    template,
                    ..
                } = ev
                {
                    assert_eq!(Some(*template), s.template(shot));
                    assert!(!launched.contains(projectile));
                    assert_eq!(tick, delay + 9 * launched.len());
                    launched.push(*projectile);
                }
            }
            m.step(&[]);
        }
        assert!(pitch > 3_000_000_000);
        assert!(m.sims[0].held_direction(first).is_none());
        assert_eq!(launched.len(), slots);
    }
}

#[test]
fn powered_identity_stations_detect_hidden_hulls_but_dog_identification_does_not() {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let mut game = Match {
        sims: paths.map(|input| coast_input(9, input).0),
        frame: 1,
    };
    game.step(&[
        spawn(&s, PLAYER, "MapNAPSIS", 16, 8),
        spawn(&s, PLAYER, "YADOG", 19, 8),
        // Sight without sonar. The station is centred in (17, 9), one cell
        // beyond its origin, and strictly excludes a distance of 15 cells.
        spawn(&s, PLAYER, "YHVR", 31, 4),
        spawn(&s, HouseId(1), "SUB", 22, 8),
        spawn(&s, HouseId(1), "SUB", 31, 9),
        spawn(&s, HouseId(1), "SUB", 32, 9),
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("PowerSupply").unwrap(),
            delta: 100,
        },
    ]);
    let station = unit(&game.sims[0], &s, "MapNAPSIS");
    let targets = [(22, 8), (31, 9), (32, 9)].map(|(x, y)| {
        let sim = &game.sims[0];
        let cell = CellCoord { x, y };
        let id = sim.entities().find(|&e| {
            sim.template(e) == s.template("SUB") && sim.position(e).unwrap().cell_floor() == cell
        });
        (cell, id.expect("enemy submarine"))
    });
    for (i, active) in [true, false, true].into_iter().enumerate() {
        if i != 0 {
            game.step(&[Command::RequestAbility {
                house: PLAYER,
                caster: station.into(),
                ability: s.ability("TogglePower").unwrap(),
            }]);
        }
        game.step(&[]);
        for sim in &game.sims {
            for (cell, submarine) in targets {
                assert_eq!(sim.fog_at(PLAYER, cell), Some(engine_sim::FogCell::Visible));
                let access = sim.visibility_access(PLAYER, submarine, &mut 8192).unwrap();
                let sensed = active && cell.x < 32;
                assert_eq!(access.tracking, sensed, "{cell:?}, power={active}");
                assert_eq!(access.visible, sensed, "{cell:?}, power={active}");
            }
        }
    }

    // A moving sensor updates when its centre enters a new cell. Fractional
    // travel inside cell 24 must not give away the target at 32 prematurely.
    let [(_, near), (_, inner), (_, edge)] = targets;
    game.step(&[
        Command::Despawn { entity: station },
        Command::Despawn { entity: near },
        Command::Despawn { entity: inner },
        spawn(&s, PLAYER, "DLPH", 24, 9),
    ]);
    let scout = unit(&game.sims[0], &s, "DLPH");
    let origin = game.sims[0].position(scout).unwrap();
    game.step(&[Command::Move {
        house: PLAYER,
        entities: vec![scout],
        target: CellCoord { x: 26, y: 9 },
        append: false,
    }]);
    let mut within = false;
    for _ in 0..60 {
        let pos = game.sims[0].position(scout).unwrap();
        let entered = pos.cell_floor().x == 25;
        for sim in &game.sims {
            let seen = sim.visibility_access(PLAYER, edge, &mut 8192).unwrap();
            assert_eq!(seen.tracking, entered, "{pos:?}");
            assert_eq!(seen.visible, entered, "{pos:?}");
        }
        if entered {
            assert!(within, "expected subcell travel before crossing");
            return;
        }
        within |= pos != origin;
        game.step(&[]);
    }
    panic!("moving detector never entered sonar range");
}
