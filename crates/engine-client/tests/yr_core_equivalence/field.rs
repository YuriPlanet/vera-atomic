// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[path = "field/contact.rs"]
mod contact;

#[path = "field/fragments.rs"]
mod fragments;

#[path = "field/clouds.rs"]
mod clouds;

#[path = "field/delivery.rs"]
mod delivery;

#[path = "field/acquisition.rs"]
mod acquisition;

#[path = "field/engagement.rs"]
mod engagement;

pub(super) fn test_yard(sim: &mut Sim, s: &Symbols) -> EntityId {
    sim.step(&[spawn(s, PLAYER, "AMCV", 11, 11)]).unwrap();
    let mcv = unit(sim, s, "AMCV");
    request(sim, s, mcv, "AMCV_Deploy");
    unit(sim, s, "GACNST")
}

fn go(sim: &mut Sim, id: EntityId, x: i32, y: i32) {
    sim.step(&[Command::Move {
        house: PLAYER,
        entities: vec![id],
        target: CellCoord { x, y },
        append: false,
    }])
    .unwrap();
    tick(sim, 25);
}

#[test]
fn control_requires_a_placed_powered_owned_site_and_recovers_after_blackout() {
    let (mut sim, s) = economy(10, 20000, &[]);
    let base = test_yard(&mut sim, &s);
    sim.step(&[spawn(&s, PLAYER, "ROBO", 30, 30)]).unwrap();
    let robot = unit(&sim, &s, "ROBO");
    let controlled = |sim: &Sim| {
        sim.visibility_access(PLAYER, robot, &mut 2048)
            .unwrap()
            .controllable
    };
    // Power tags change during event resolution. Admission uses the last
    // refreshed status, so an order made before reconnection must not resume.
    let reconnect = |sim: &mut Sim| {
        assert!(!controlled(sim));
        tick(sim, 1);
        assert!(controlled(sim));
    };
    let start = sim.position(robot);
    let ground = sim.spatial_pose(robot).unwrap().z;
    let plant = build(&mut sim, &s, base, "GAPOWR", 15, 10);
    let control = order(&mut sim, &s, base, "GAROBO_Build", "GAROBO");
    go(&mut sim, robot, 36, 30);
    assert_eq!(sim.position(robot), start);
    place(&mut sim, &s, control, 11, 15);
    reconnect(&mut sim);
    go(&mut sim, robot, 36, 30);
    assert_ne!(sim.position(robot), start);
    let raised = sim.spatial_pose(robot).unwrap().z;
    assert!(raised > ground);
    request(&mut sim, &s, plant, "Structure_Sell");
    assert_eq!(
        sim.counter(
            ScopeTarget::House(PLAYER),
            s.counter("Power_Supply").unwrap()
        ),
        Some(0)
    );
    tick(&mut sim, 4);
    let powerless = sim.position(robot);
    assert!(!controlled(&sim));
    let falling = sim.spatial_pose(robot).unwrap().z;
    assert!(falling < raised && falling > ground);
    go(&mut sim, robot, 40, 30);
    assert_eq!(sim.position(robot), powerless);
    tick(&mut sim, 10);
    assert_eq!(sim.spatial_pose(robot).unwrap().z, ground);
    build(&mut sim, &s, base, "GAPOWR", 15, 10);
    reconnect(&mut sim);
    go(&mut sim, robot, 41, 30);
    assert_ne!(sim.position(robot), powerless);
    assert!(sim.spatial_pose(robot).unwrap().z > ground);
    request(&mut sim, &s, control, "Structure_Sell");
    tick(&mut sim, 4);
    let stranded = sim.position(robot);
    go(&mut sim, robot, 45, 30);
    assert_eq!(sim.position(robot), stranded);
}

#[test]
fn approach_board_unload_and_hero_limit_survive_live_orders() {
    let (mut sim, s) = economy(10, 20000, &[]);
    let base = test_yard(&mut sim, &s);
    build(&mut sim, &s, base, "GAPOWR", 15, 10);
    let barracks = build(&mut sim, &s, base, "GAPILE", 11, 15);
    let hero = order(&mut sim, &s, barracks, "TANY_Train", "TANY");
    tick(&mut sim, 30);
    let balance = funds(&sim, &s);
    request(&mut sim, &s, barracks, "TANY_Train");
    assert_eq!(balance, funds(&sim, &s));
    assert!(sim.production_queue(barracks).is_empty());
    sim.step(&[spawn(&s, PLAYER, "BFRT", 18, 20)]).unwrap();
    let vehicle = unit(&sim, &s, "BFRT");
    request(&mut sim, &s, hero, "Ability_EmbarkCarrier");
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: hero.into(),
        cast: sim.cast_sessions(hero)[0].id,
        target: AbilityTarget::Entity(vehicle),
    }])
    .unwrap();
    tick(&mut sim, 180);
    assert_eq!(
        sim.container_templates(vehicle).count(),
        1,
        "{:?}",
        sim.diagnostics()
    );
    request(&mut sim, &s, barracks, "TANY_Train");
    assert!(sim.production_queue(barracks).is_empty());
    request(&mut sim, &s, vehicle, "Ability_ExitCarrier");
    tick(&mut sim, 3);
    assert_eq!(sim.container_templates(vehicle).count(), 0);
    assert!(sim.position(hero).is_some());
    sim.step(&[Command::Despawn { entity: hero }]).unwrap();
    request(&mut sim, &s, barracks, "TANY_Train");
    assert!(!sim.production_queue(barracks).is_empty());
}

#[test]
fn deployed_guard_and_both_defense_lines_have_real_air_interactions() {
    for (unit_name, target) in [
        ("GGI_FormDeployed", "ZEP"),
        ("FLAKT", "JUMPJET"),
        ("APOC", "SHAD"),
        ("MTNK", "SHAD"),
        ("SHAD", "ZEP"),
        ("ZEP", "AMCV"),
        ("MGTK", "SMCV"),
        ("TTNK", "AMCV"),
        ("SREF", "SMCV"),
        ("SHK", "AMCV"),
        ("BRUTE", "AMCV"),
        ("BRUTE", "ENGINEER"),
        ("VIRUS", "ENGINEER"),
        ("YTNK", "ZEP"),
        ("YTNK", "AMCV"),
        ("DISK", "SMCV"),
        ("YADOG", "ENGINEER"),
        ("YDOG", "ENGINEER"),
    ] {
        let (mut sim, s) = economy(10, 0, &[]);
        sim.step(&[
            // The first shared slot is west of center. The short contact action
            // needs the near neighbor. Ranged actions require minimum separation.
            spawn(
                &s,
                HouseId(1),
                target,
                if unit_name == "BRUTE" { 13 } else { 15 },
                12,
            ),
        ])
        .unwrap();
        let victim = sim
            .entities()
            .find(|&e| sim.owner(e) == Some(HouseId(1)))
            .unwrap();
        if target == "SHAD" && unit_name == "APOC" {
            sim.step(&[Command::Patrol {
                house: HouseId(1),
                entities: vec![victim],
                points: vec![CellCoord { x: 17, y: 12 }, CellCoord { x: 16, y: 12 }],
                append: false,
            }])
            .unwrap();
            tick(&mut sim, 20);
            assert_eq!(
                sim.spatial_pose(victim).unwrap().layer,
                engine_sim::Layer::Air
            );
        } else if target == "SHAD" {
            assert_eq!(
                sim.spatial_pose(victim).unwrap().layer,
                engine_sim::Layer::Ground
            );
        }
        let hp = sim.health(victim).unwrap().0;
        sim.step(&[spawn(&s, PLAYER, unit_name, 14, 12)]).unwrap();
        let coords = [
            sim.position(unit(&sim, &s, unit_name)),
            sim.position(victim),
        ];
        if unit_name == "SHAD" {
            // CanPassiveAquire=no. A live target still accepts an attack order.
            tick(&mut sim, 18);
            assert_eq!(sim.health(victim).unwrap().0, hp);
            sim.step(&[Command::Attack {
                house: PLAYER,
                entities: vec![unit(&sim, &s, unit_name)],
                target: victim,
            }])
            .unwrap();
        }
        tick(&mut sim, 170);
        assert!(
            sim.health(victim).is_none_or(|(now, _)| now < hp),
            "{unit_name} -> {target} {coords:?} {:?}",
            sim.diagnostics()
        );
    }
}

#[test]
fn one_shot_commands_are_deliberate_and_use_the_same_single_death_payload() {
    for (side, who, weapon) in [(7, "TERROR", "TerrorBomb"), (5, "DTRUCK", "Demobomb")] {
        let mut observed = Vec::new();
        for early in [false, true] {
            let (mut sim, s) = economy(side, 0, &[]);
            sim.step(&[
                spawn(&s, PLAYER, who, 20, 20),
                spawn(&s, HouseId(1), "AMCV", 21, 20),
            ])
            .unwrap();
            let source = unit(&sim, &s, who);
            let near = sim
                .entities()
                .find(|&e| sim.owner(e) == Some(HouseId(1)))
                .unwrap();
            tick(&mut sim, 30);
            assert!(sim.is_alive(source), "passive trigger {who}");
            sim.set_presentation_enabled(true);
            let before = sim.health(near).unwrap().0;
            if early {
                sim.step(&[spawn(&s, HouseId(1), "MGTK", 16, 20)]).unwrap();
            } else {
                let skill = sim.context_cast(PLAYER, source, near).expect("context");
                assert_eq!(s.ability(weapon), Some(skill));
                sim.step(&[Command::RequestAbility {
                    house: PLAYER,
                    caster: source.into(),
                    ability: skill,
                }])
                .unwrap();
                let select = Command::SelectAbilityTarget {
                    stage: 0,
                    attempt: 0,
                    house: PLAYER,
                    caster: source.into(),
                    cast: sim.cast_sessions(source)[0].id,
                    target: AbilityTarget::Entity(near),
                };
                sim.step(&[select.clone(), select]).unwrap();
            }
            let rad = engine_schema::CellFieldId(
                s.iter()
                    .find(|i| {
                        i.kind == engine_schema::RuleKind::CellField && i.name == "Field_Radiation"
                    })
                    .unwrap()
                    .id,
            );
            let mut first = None;
            let mut fallout = 0;
            for _ in 0..195 {
                for event in sim.presentation_events() {
                    if let engine_sim::PresentationEvent::DamageApplied {
                        environmental: true,
                        entity,
                        previous,
                        current,
                        ..
                    } = event
                        && *entity == near
                    {
                        fallout += previous - current;
                    }
                }
                if sim.active_field_sites() > 0 && first.is_none() {
                    first = Some(sim.field_level(CellCoord { x: 20, y: 20 }, rad));
                }
                tick(&mut sim, 1);
            }
            assert_eq!(first, if who == "DTRUCK" { Some(100) } else { None });
            assert_eq!(sim.active_field_sites(), 0);
            assert!(
                !sim.is_alive(source),
                "{who} {early} {:?}",
                sim.diagnostics()
            );
            let delta = before - sim.health(near).unwrap().0;
            assert!(
                delta > 0,
                "no payload {who} {early} {:?}",
                sim.diagnostics()
            );
            // Impact is identical. The global pulse phase can differ by one tick.
            if who == "DTRUCK" {
                assert!(fallout > 0)
            } else {
                assert_eq!(fallout, 0)
            }
            observed.push(delta - fallout);
        }
        assert_eq!(observed[0], observed[1], "double payload {who}");
    }
}

#[test]
fn low_power_and_manual_switch_revoke_only_their_own_factor() {
    use engine_schema::ModifierKind::BuildSpeed;
    let (mut sim, s) = match_with(switchable_factories(), 0, 20000, &[]);
    let yard = test_yard(&mut sim, &s);
    build(&mut sim, &s, yard, "GAPOWR", 15, 10);
    let factory = build(&mut sim, &s, yard, "GAPILE", 11, 15);
    let balance = |sim: &Sim, name| {
        sim.counter(ScopeTarget::House(PLAYER), s.counter(name).unwrap())
            .unwrap()
    };
    let supply = balance(&sim, "Power_Supply");
    let load = balance(&sim, "Power_Demand");
    let adjust = |sim: &mut Sim, delta| {
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Power_Demand").unwrap(),
            delta,
        }])
        .unwrap();
        tick(sim, 16);
    };
    let deficit = supply * 3 / 2 - load;
    let slow = (supply << 32) / (load + deficit);
    adjust(&mut sim, deficit);
    assert_eq!(sim.modifier_factor(factory, BuildSpeed), Some(slow));
    for restore in [false, true] {
        request(&mut sim, &s, factory, "Structure_TogglePower");
        adjust(&mut sim, if restore { -deficit } else { 0 });
        assert_eq!(sim.modifier_factor(factory, BuildSpeed), Some(0));
        request(&mut sim, &s, factory, "Structure_TogglePower");
        tick(&mut sim, 16);
        assert_eq!(
            sim.modifier_factor(factory, BuildSpeed),
            Some(if restore { 1 << 32 } else { slow })
        );
    }
    assert_eq!(balance(&sim, "Power_Demand"), load);
    // Check both clamps and one ratio inside the interval. Restore the
    // original demand after every trial so the probes remain independent.
    for (demand, rate) in [
        (supply + 1, (4_i64 << 32) / 5),
        (supply * 3, 1 << 31),
        (supply, 1 << 32),
    ] {
        adjust(&mut sim, demand - load);
        assert_eq!(sim.modifier_factor(factory, BuildSpeed), Some(rate));
        adjust(&mut sim, load - demand);
    }
}

#[test]
fn work_rates_count_only_installed_active_peers_of_the_same_line() {
    use engine_schema::ModifierKind::BuildSpeed;
    for (index, input) in inputs()
        .into_iter()
        .chain([switchable_factories()])
        .enumerate()
    {
        let (mut sim, s) = match_with(input, 0, 20000, &[]);

        let yard = test_yard(&mut sim, &s);
        build(&mut sim, &s, yard, "GAPOWR", 15, 10);
        let first = build(&mut sim, &s, yard, "GAPILE", 11, 15);
        let second = order(&mut sim, &s, yard, "GAPILE_Build", "GAPILE");
        tick(&mut sim, 16);
        assert_eq!(sim.modifier_factor(first, BuildSpeed), Some(1 << 32));
        place(&mut sim, &s, second, 15, 15);
        tick(&mut sim, 16);
        for id in [first, second] {
            assert_eq!(sim.modifier_factor(id, BuildSpeed), Some(5 << 30));
        }
        assert_eq!(sim.modifier_factor(yard, BuildSpeed), Some(1 << 32));

        // A grid deficit affects both production lines. Only the two
        // barracks share the 1.25 multiplier, so their effective speed is 5/8.
        let supply = sim
            .counter(
                ScopeTarget::House(PLAYER),
                s.counter("Power_Supply").unwrap(),
            )
            .unwrap();
        let demand = s.counter("Power_Demand").unwrap();
        let shortfall = supply * 2 - sim.counter(ScopeTarget::House(PLAYER), demand).unwrap();
        assert!(supply > 0 && shortfall > 0);
        for (delta, rate) in [(shortfall, 1_i64 << 31), (-shortfall, 1_i64 << 32)] {
            sim.step(&[Command::AddCounter {
                target: ScopeTarget::House(PLAYER),
                counter: demand,
                delta,
            }])
            .unwrap();
            tick(&mut sim, 16);
            assert_eq!(sim.modifier_factor(yard, BuildSpeed), Some(rate));
            for id in [first, second] {
                assert_eq!(sim.modifier_factor(id, BuildSpeed), Some(rate * 5 / 4));
            }
        }
        request(&mut sim, &s, second, "Structure_TogglePower");
        tick(&mut sim, 16);
        if index == 3 {
            assert_eq!(sim.modifier_factor(second, BuildSpeed), Some(0));
        } else {
            // Stock factories reject manual switching. Losing one does revoke its contribution.
            assert_eq!(sim.modifier_factor(first, BuildSpeed), Some(5 << 30));
            assert_eq!(sim.modifier_factor(second, BuildSpeed), Some(5 << 30));
            sim.step(&[Command::Despawn { entity: second }]).unwrap();
            tick(&mut sim, 16);
        }
        assert_eq!(sim.modifier_factor(first, BuildSpeed), Some(1 << 32));
    }
}

/// The UI has already named an exact executor. Replay that decision without
/// a client, including a simultaneous targeted weapon and control outage.
#[test]
fn field_orders_and_producer_choice_match_all_three_inputs_each_frame() {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(new_match),
        frame: 0,
    };
    m.sims[0].set_presentation_enabled(true);
    let issue = |caster: EntityId, name: &str| Command::RequestAbility {
        house: PLAYER,
        caster: caster.into(),
        ability: s.ability(name).unwrap(),
    };
    m.step(&[
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Economy_Credits").unwrap(),
            delta: 1000,
        },
        spawn(&s, PLAYER, "AMCV", 12, 10),
        spawn(&s, HouseId(1), "PCV", 28, 28),
    ]);
    m.step(&[issue(unit(&m.sims[0], &s, "AMCV"), "AMCV_Deploy")]);
    let install = |m: &mut Match, name: &str, x| {
        m.step(&[spawn(&s, PLAYER, name, x, 9)]);
        let site = find(&m.sims[0], &s, name)
            .into_iter()
            .find(|&id| m.sims[0].is_blueprint_pending(id) == Some(true))
            .unwrap();
        m.step(&[issue(site, "Ability_PlaceBuilding")]);
        m.place(site);
        assert_eq!(m.sims[0].is_blueprint_pending(site), Some(false), "{name}");
        site
    };
    install(&mut m, "GAPOWR", 16);
    let first = install(&mut m, "GAPILE", 19);
    let second = install(&mut m, "GAPILE", 22);
    let center = install(&mut m, "GAROBO", 8);
    m.step(&[
        spawn(&s, PLAYER, "ROBO", 11, 16),
        spawn(&s, PLAYER, "CAOS", 22, 25),
        spawn(&s, HouseId(1), "ENGINEER", 24, 25),
    ]);
    let drone = unit(&m.sims[0], &s, "CAOS");
    let tank = unit(&m.sims[0], &s, "ROBO");
    let enemy = m.sims[0]
        .entities()
        .find(|&id| m.sims[0].template(id) == s.template("ENGINEER"))
        .unwrap();
    let move_to = |x| Command::Move {
        house: PLAYER,
        entities: vec![tank],
        target: CellCoord { x, y: 16 },
        append: false,
    };
    let rally = |factory, x| Command::SetRallyPoint {
        house: PLAYER,
        factories: vec![factory],
        target: CellCoord { x, y: 15 },
    };
    m.step(&[
        issue(second, "Factory_SetPrimary"),
        rally(first, 20),
        rally(second, 23),
        move_to(17),
    ]);
    let condition = engine_schema::ConditionId(
        s.iter()
            .find(|binding| {
                binding.kind == RuleKind::Condition && binding.name == "Factory_ChosenProducer"
            })
            .unwrap()
            .id,
    );
    for sim in &m.sims {
        assert!(
            !sim.observe_entity_condition(PLAYER, first, condition, &mut 1024)
                .unwrap()
        );
        assert!(
            sim.observe_entity_condition(PLAYER, second, condition, &mut 1024)
                .unwrap()
        );
    }
    m.step(&[
        issue(second, "E1_Train"),
        issue(center, "Structure_TogglePower"),
        Command::Attack {
            house: PLAYER,
            entities: vec![drone],
            target: enemy,
        },
    ]);
    m.until(m.frame + 5);
    let controlled = |m: &Match, id, owner| {
        m.sims[0]
            .visibility_access(owner, id, &mut 2048)
            .unwrap()
            .controllable
    };
    assert!(!controlled(&m, tank, PLAYER));
    assert!(!controlled(&m, enemy, HouseId(1)));
    assert!(
        m.sims[0]
            .ability_cooldown_until(drone, s.ability("ChaosAttack").unwrap())
            .is_some()
    );
    m.step(&[move_to(18)]);
    m.step(&[issue(center, "Structure_TogglePower")]);
    m.until(m.frame + 25);
    assert!(controlled(&m, tank, PLAYER));
    let parked = m.sims[0].position(tank).unwrap().cell_floor();
    assert!(parked.x < 14);
    m.until(m.frame + 180);
    assert_eq!(m.sims[0].position(tank).unwrap().cell_floor(), parked);
    let gi = unit(&m.sims[0], &s, "E1");
    assert_eq!(
        m.sims[0].position(gi).unwrap().cell_floor(),
        CellCoord { x: 23, y: 15 }
    );
}
