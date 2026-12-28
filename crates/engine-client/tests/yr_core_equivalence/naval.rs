// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[path = "naval/grip.rs"]
mod grip;
#[path = "naval/launchers.rs"]
mod launchers;
#[path = "naval/parasites.rs"]
mod parasites;
#[path = "naval/sonar.rs"]
mod sonar;
#[path = "naval/waves.rs"]
mod waves;
fn coast(side: u32) -> (Sim, Symbols) {
    coast_input(side, PLAIN.clone())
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
        counter: input.symbols.counter("Economy_Credits").unwrap(),
        delta: 20000,
    }])
    .unwrap();
    (sim, input.symbols)
}

#[test]
fn naval_real_yards_reject_remote_coast_and_launch_onto_water() {
    for (side, mcv, deploy, yard, plant, refinery, dock, boat, warship) in [
        (
            0,
            "AMCV",
            "AMCV_Deploy",
            "GACNST",
            "GAPOWR",
            "GAREFN",
            "GAYARD",
            "LCRF",
            "DEST",
        ),
        (
            5,
            "SMCV",
            "SMCV_Deploy",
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
        let plan = order(&mut sim, &s, base, &format!("{dock}_Build"), dock);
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
            let ship = order(&mut sim, &s, plan, &format!("{product}_Train"), product);
            assert!(sim.spatial_pose(ship).unwrap().position.cell_floor().x >= 20);
        }
    }
}

pub(super) fn embark(sim: &mut Sim, s: &Symbols, passenger: EntityId, host: EntityId) {
    request(sim, s, passenger, "Ability_EmbarkCarrier");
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
    for (tank, craft) in [("MTNK", "LCRF"), ("HTNK", "SAPC")] {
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
                s.tag("Transport_FootPassenger").unwrap()
            ));
            embark(&mut sim, &s, passenger, carrier);
            assert_eq!(sim.container_slots(carrier).count(), (n + 1).min(4) * 3);
            assert_eq!(sim.spatial_pose(passenger).is_some(), n == 4);
        }
        request(&mut sim, &s, carrier, "Ability_ExitCarrier");
        tick(&mut sim, 3);
        assert_eq!(sim.container_slots(carrier).count(), 0);
    }
    for host in ["BFRT", "SHAD"] {
        let (mut sim, s) = coast(0);
        sim.step(&[
            spawn(&s, PLAYER, host, 10, 10),
            spawn(&s, PLAYER, "MTNK", 9, 10),
        ])
        .unwrap();
        let carrier = unit(&sim, &s, host);
        let tank = unit(&sim, &s, "MTNK");
        assert_eq!(sim.context_cast(PLAYER, tank, carrier), None);
        embark(&mut sim, &s, tank, carrier);
        assert_eq!(sim.container_slots(carrier).count(), 0);
        assert!(sim.spatial_pose(tank).is_some());
    }
}

#[test]
fn naval_ships_fire_the_expected_round_and_damage_surface_or_air_targets() {
    for (side, ship, victim, round) in [
        (0, "DEST", "SAPC", "155mm_Projectile"),
        (5, "HYD", "LCRF", "HYD_Primary_Projectile"),
        (5, "HYD", "ZEP", "HYD_Secondary_Projectile"),
        (0, "AEGIS", "ZEP", "Medusa_Projectile"),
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
            0,
            "AMCV",
            "AMCV_Deploy",
            "GACNST",
            "GAPOWR",
            "GAYARD",
            "AEGIS",
            "AMRADR",
        ),
        (
            5,
            "SMCV",
            "SMCV_Deploy",
            "NACNST",
            "NAPOWR",
            "NAYARD",
            "DRED",
            "NATECH",
        ),
        (
            9,
            "PCV",
            "PCV_Deploy",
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
            let action = format!("{ship}_Train");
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
            request(&mut sim, &s, plan, "Structure_TogglePower");
            assert_eq!(
                sim.has_tag(ScopeTarget::Entity(plan), s.tag("Power_Off").unwrap()),
                opt_in
            );
            if opt_in {
                tick(&mut sim, 1300);
                assert!(find(&sim, &s, ship).is_empty());
                assert_eq!(sim.production_queue(plan).len(), 1);
                request(&mut sim, &s, plan, "Structure_TogglePower");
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
        request(&mut sim, &s, mcv, "SMCV_Deploy");
        let base = unit(&sim, &s, "NACNST");
        build(&mut sim, &s, base, "NAPOWR", 15, 10);
        sim.step(&[spawn(&s, PLAYER, factory, 11, 15)]).unwrap();
        let host = unit(&sim, &s, factory);
        place(&mut sim, &s, host, 11, 15);
        let action = format!("{product}_Train");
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
    request(&mut sim, &s, caster, "IVAN_Bomber");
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
            .find(|x| x.kind == RuleKind::Status && x.name == "State_IvanBomb")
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
        spawn(&s, PLAYER, "E1", 9, 10),
    ]);
    let host = unit(&m.sims[0], &s, "SHAD");
    let rider = unit(&m.sims[0], &s, "E1");
    let issue = |caster: engine_sim::EntityId, name| Command::RequestAbility {
        house: PLAYER,
        caster: caster.into(),
        ability: s.ability(name).unwrap(),
    };
    assert!(m.sims[0].uses_flight_orders(host));
    assert_eq!(
        m.sims[0].context_cast(PLAYER, rider, host),
        s.ability("Ability_EmbarkCarrier")
    );
    m.step(&[issue(rider, "Ability_EmbarkCarrier")]);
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
        m.step(&[issue(host, "Ability_ExitCarrier")]);
        m.until(m.frame + 120);
        assert!(m.sims[0].spatial_pose(rider).is_none());
        let pose = m.sims[0].spatial_pose(host).unwrap();
        assert_eq!(pose.position.cell_floor(), target);
        assert_eq!(pose.layer, engine_sim::Layer::Ground);
    }
    m.step(&[issue(host, "Ability_ExitCarrier")]);
    m.until(m.frame + 3);
    assert_eq!(m.sims[0].container_slots(host).count(), 0);
    assert!(m.sims[0].spatial_pose(rider).is_some());
}

#[test]
fn power_loss_only_sinks_unsupported_ground_occupants() {
    let (mut sim, s) = coast(10);
    sim.step(&[spawn(&s, PLAYER, "AMCV", 11, 11)]).unwrap();
    let mobile = unit(&sim, &s, "AMCV");
    request(&mut sim, &s, mobile, "AMCV_Deploy");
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
    request(&mut sim, &s, plant, "Structure_Sell");
    tick(&mut sim, 10);
    assert!(sim.health(afloat).is_none());
    for name in ["ROBO", "LCRF", "SAPC", "YHVR"] {
        let id = unit(&sim, &s, name);
        assert!(sim.position(id).is_some(), "{name}");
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
        spawn(&s, PLAYER, "NAPSIS_OnMap", 16, 8),
        spawn(&s, PLAYER, "YADOG", 19, 8),
        // Sight without sonar. The station is centred in (17, 9), one cell
        // beyond its origin, and strictly excludes a distance of 15 cells.
        spawn(&s, PLAYER, "YHVR", 31, 4),
        spawn(&s, HouseId(1), "SUB", 22, 8),
        spawn(&s, HouseId(1), "SUB", 31, 9),
        spawn(&s, HouseId(1), "SUB", 32, 9),
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Power_Supply").unwrap(),
            delta: 100,
        },
    ]);
    let station = unit(&game.sims[0], &s, "NAPSIS_OnMap");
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
                ability: s.ability("Structure_TogglePower").unwrap(),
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
