// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn charge(sim: &Sim, s: &Symbols, house: HouseId, name: &str) -> i64 {
    sim.counter(ScopeTarget::House(house), s.counter(name).unwrap())
        .unwrap()
}

fn capture(sim: &mut Sim, s: &Symbols, h: HouseId, host: EntityId, x: i32) {
    sim.step(&[spawn(s, h, "ENGINEER", x - 1, 10)]).unwrap();
    let id = sim
        .entities()
        .find(|&id| sim.owner(id) == Some(h) && sim.template(id) == s.template("ENGINEER"))
        .unwrap();
    sim.step(&[Command::RequestAbility {
        house: h,
        caster: id.into(),
        ability: s.ability("CaptureBuilding").unwrap(),
    }])
    .unwrap();
    sim.step(&[Command::SelectAbilityTarget {
        house: h,
        caster: id.into(),
        cast: sim.cast_sessions(id)[0].id,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(host),
    }])
    .unwrap();
    assert_eq!(sim.owner(host), Some(h));
}

#[test]
fn tech_airport_changes_hands_and_only_last_loss_resets_charge() {
    for input in inputs() {
        let (mut sim, s) = match_with_houses(input, 9, 0, &[], true);
        let neutral = HouseId(2);
        let enemy = HouseId(1);
        sim.step(&[spawn(&s, neutral, "NeutralMarker", 2, 2)])
            .unwrap();
        sim.step(&[
            spawn(&s, neutral, "CAAIRP", 10, 10),
            spawn(&s, neutral, "CAAIRP", 20, 10),
        ])
        .unwrap();
        let airports: Vec<_> = sim
            .entities()
            .filter(|&e| sim.template(e) == s.template("CAAIRP"))
            .collect();
        let [a, b] = airports[..] else { panic!() };
        assert_eq!(sim.is_blueprint_pending(a), Some(false));
        let stock = "ParaDropStock";
        capture(&mut sim, &s, PLAYER, a, 10);
        tick(&mut sim, 3596);
        capture(&mut sim, &s, PLAYER, b, 20);
        assert_eq!(charge(&sim, &s, PLAYER, stock), 0);
        tick(&mut sim, 1);
        assert_eq!(charge(&sim, &s, PLAYER, stock), 1);
        assert_eq!(charge(&sim, &s, neutral, stock), 0);
        capture(&mut sim, &s, enemy, a, 10);
        assert_eq!(charge(&sim, &s, PLAYER, stock), 1);
        sim.step(&[Command::Despawn { entity: b }]).unwrap();
        assert_eq!(charge(&sim, &s, PLAYER, stock), 0);
        assert_eq!(charge(&sim, &s, enemy, stock), 0);
        tick(&mut sim, 3599);
        assert_eq!(charge(&sim, &s, enemy, stock), 1);
    }
}

#[test]
fn air_support_only_charges_from_placed_facilities_even_without_power() {
    for (side, vehicle, deploy, base, plant, refinery, provider, stock) in [
        (
            0,
            "AMCV",
            "Deploy",
            "GACNST",
            "GAPOWR",
            "GAREFN",
            "AMRADR",
            "AmericanParaDropStock",
        ),
        (
            5,
            "SMCV",
            "DeploySoviet",
            "NACNST",
            "NAPOWR",
            "NAREFN",
            "NARADR",
            "SpyPlaneStock",
        ),
    ] {
        let (mut sim, s) = economy(side, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, vehicle, 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, vehicle);
        request(&mut sim, &s, mcv, deploy);
        let yard = unit(&sim, &s, base);
        let power = build(&mut sim, &s, yard, plant, 15, 10);
        build(&mut sim, &s, yard, refinery, 17, 13);
        let plan = order(&mut sim, &s, yard, &format!("Build{provider}"), provider);
        tick(&mut sim, 3601);
        assert_eq!(charge(&sim, &s, PLAYER, stock), 0);
        sim.step(&[Command::Despawn { entity: power }]).unwrap();
        place(&mut sim, &s, plan, 13, 14);
        tick(&mut sim, 3599);
        assert_eq!(charge(&sim, &s, PLAYER, stock), 0);
        tick(&mut sim, 1);
        assert_eq!(charge(&sim, &s, PLAYER, stock), 1);
        dispatch(
            &mut sim,
            &s,
            if side == 0 {
                "AmericanParaDropSpecial"
            } else {
                "SpyPlaneSpecial"
            },
        );
        let plane = unit(&sim, &s, if side == 0 { "PDPLANE" } else { "SPYP" });
        assert_eq!(charge(&sim, &s, PLAYER, stock), 0);
        if side == 0 {
            assert_eq!(sim.container_templates(plane).count(), 8);
        }
        tick(&mut sim, 3599);
        assert_eq!(charge(&sim, &s, PLAYER, stock), 0);
        assert!(sim.owner(plane).is_none());
        tick(&mut sim, 1);
        assert_eq!(charge(&sim, &s, PLAYER, stock), 1);
        sim.step(&[Command::Despawn { entity: plan }]).unwrap();
        assert_eq!(charge(&sim, &s, PLAYER, stock), 0);
    }
}

pub(super) fn dispatch(sim: &mut Sim, s: &Symbols, ability: &str) {
    let caster = engine_sim::AbilityCaster::House(PLAYER);
    sim.step(&[Command::RequestAbility {
        house: PLAYER,
        caster,
        ability: s.ability(ability).unwrap(),
    }])
    .unwrap();
    let cast = sim.cast_sessions(caster)[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        house: PLAYER,
        caster,
        cast,
        attempt: 0,
        stage: 0,
        target: AbilityTarget::Cell(CellCoord { x: 28, y: 22 }),
    }])
    .unwrap();
}

#[test]
fn tech_flight_uses_the_captor_roster() {
    for (side, id, member, count) in [
        (0, "ParaDropSpecial", "GI", 6),
        (5, "ParaDropSoviet", "E2", 9),
        (9, "ParaDropYuri", "INIT", 6),
    ] {
        for input in inputs() {
            let (mut sim, s) = match_with_houses(input, side, 0, &[], true);
            sim.step(&[spawn(&s, HouseId(2), "CAAIRP", 10, 10)])
                .unwrap();
            let airport = sim
                .entities()
                .find(|&h| sim.template(h) == s.template("CAAIRP"))
                .unwrap();
            capture(&mut sim, &s, PLAYER, airport, 10);
            tick(&mut sim, 3600);
            dispatch(&mut sim, &s, id);
            assert_eq!(
                charge(&sim, &s, PLAYER, "ParaDropStock"),
                0,
                "{:?}",
                sim.diagnostics()
            );
            let aircraft = unit(&sim, &s, "PDPLANE");
            assert_eq!(sim.container_templates(aircraft).count(), count);
            let ids: Vec<_> = sim
                .entities()
                .filter(|&h| sim.template(h) == s.template(member))
                .collect();
            assert_eq!(ids.len(), count);
            assert!(ids.iter().all(|&h| sim.spatial_pose(h).is_none()));
            tick(&mut sim, 300);
            assert!(
                ids.iter()
                    .all(|&h| sim.spatial_pose(h).is_some_and(|pose| pose.z.to_bits() > 0)),
                "side={side} {:?} {:?}",
                ids.iter().map(|&e| sim.spatial_pose(e)).collect::<Vec<_>>(),
                sim.diagnostics()
            );
            tick(&mut sim, 600);
            assert!(sim.owner(aircraft).is_none());
            assert!(
                ids.iter().all(|&h| sim
                    .spatial_pose(h)
                    .is_some_and(|pose| pose.z.to_bits() == 0)),
                "side={side} {:?} {:?}",
                ids.iter().map(|&e| sim.spatial_pose(e)).collect::<Vec<_>>(),
                sim.diagnostics()
            );
        }
    }
}

#[test]
fn installed_source_pauses_and_restores_exact_remaining_grid_charge() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 5, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, "SMCV", 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, "SMCV");
        request(&mut sim, &s, mcv, "DeploySoviet");
        sim.step(&[spawn(&s, PLAYER, "NAIRON", 2, 2)]).unwrap();
        let generator = unit(&sim, &s, "NAIRON");
        let stock = |sim: &Sim| charge(sim, &s, PLAYER, "NAIRONCharge");
        let clock = engine_schema::UiBindingId(
            s.iter()
                .find(|e| e.kind == RuleKind::UiBinding && e.name == "NAIRONClock")
                .unwrap()
                .id,
        );
        assert_eq!(sim.public_timer(clock, PLAYER), None);
        assert_eq!(sim.public_timer(clock, HouseId(1)), None);
        let online =
            |sim: &Sim| sim.has_tag(ScopeTarget::House(PLAYER), s.tag("NAIRONEnabled").unwrap());
        let supply = |delta| Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("PowerSupply").unwrap(),
            delta,
        };
        assert_eq!(stock(&sim), 0);
        place(&mut sim, &s, generator, 15, 10);
        assert_eq!(charge(&sim, &s, PLAYER, "PowerDemand"), 200);
        assert_eq!(stock(&sim), 1);
        assert!(!online(&sim));
        tick(&mut sim, 50);
        assert_eq!(sim.public_timer(clock, PLAYER), Some((4500, true)));
        sim.step(&[supply(200)]).unwrap();
        assert!(online(&sim));
        tick(&mut sim, 99);
        request(&mut sim, &s, generator, "TogglePower");
        assert!(!online(&sim));
        tick(&mut sim, 53);
        assert_eq!(sim.public_timer(clock, PLAYER), Some((4400, true)));
        request(&mut sim, &s, generator, "TogglePower");
        assert!(online(&sim));
        tick(&mut sim, 4399);
        assert_eq!(stock(&sim), 1);
        tick(&mut sim, 1);
        assert_eq!(stock(&sim), 2);
        assert_eq!(sim.public_timer(clock, PLAYER), Some((0, false)));
        sim.step(&[supply(-200)]).unwrap();
        assert!(!online(&sim));
        assert_eq!(stock(&sim), 2);
        sim.step(&[supply(200)]).unwrap();
        assert!(online(&sim));
        // Releasing over an empty area still starts one cooldown.
        dispatch(&mut sim, &s, "IronCurtainSpecial");
        assert_eq!(stock(&sim), 1, "{:?}", sim.diagnostics());
        tick(&mut sim, 4499);
        assert_eq!(stock(&sim), 1);
        tick(&mut sim, 1);
        assert_eq!(stock(&sim), 2);
        sim.step(&[
            spawn(&s, PLAYER, "HTNK", 27, 21),
            spawn(&s, PLAYER, "HTNK", 30, 22),
            spawn(&s, PLAYER, "E2", 29, 23),
        ])
        .unwrap();
        let hulls = find(&sim, &s, "HTNK");
        assert_eq!(hulls.len(), 2);
        let troop = unit(&sim, &s, "E2");
        let shield = engine_schema::StatusId(
            s.iter()
                .find(|x| x.kind == RuleKind::Status && x.name == "IronCurtain")
                .unwrap()
                .id,
        );
        dispatch(&mut sim, &s, "IronCurtainSpecial");
        assert_eq!(stock(&sim), 1);
        assert!(sim.template(troop).is_none());
        assert_eq!(
            sim.observe_status_remaining(hulls[0], shield),
            Some((750, 750))
        );
        assert_eq!(sim.observe_status_remaining(hulls[1], shield), None);
        tick(&mut sim, 749);
        assert_eq!(
            sim.observe_status_remaining(hulls[0], shield),
            Some((1, 750))
        );
        tick(&mut sim, 1);
        assert_eq!(sim.observe_status_remaining(hulls[0], shield), None);
        sim.step(&[Command::Despawn { entity: generator }]).unwrap();
        assert_eq!(sim.public_timer(clock, PLAYER), None);
        assert_eq!(stock(&sim), 0);
        assert!(!online(&sim));
    }
}

#[test]
fn grid_follows_factory_prerequisites_room_switch_and_one_order_limit() {
    for (side, enabled) in [(5, true), (5, false), (10, false), (10, true)] {
        let (mut sim, s) = economy(side, 10000, &[]);
        if !enabled {
            sim.step(&[Command::AddCounter {
                target: ScopeTarget::Global,
                counter: s.counter("StrategicEnabled").unwrap(),
                delta: -1,
            }])
            .unwrap();
        }
        sim.step(&[spawn(&s, PLAYER, "SMCV", 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, "SMCV");
        request(&mut sim, &s, mcv, "DeploySoviet");
        let yard = unit(&sim, &s, "NACNST");
        if side == 5 {
            request(&mut sim, &s, yard, "BuildNAIRON");
            assert!(sim.production_queue(yard).is_empty());
            sim.step(&[spawn(&s, PLAYER, "NATECH", 2, 2)]).unwrap();
            let lab = unit(&sim, &s, "NATECH");
            place(&mut sim, &s, lab, 15, 10);
        }
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("PowerSupply").unwrap(),
            delta: 500,
        }])
        .unwrap();
        let cash = funds(&sim, &s);
        if !enabled {
            request(&mut sim, &s, yard, "BuildNAIRON");
            assert!(sim.production_queue(yard).is_empty());
            assert_eq!(funds(&sim, &s), cash);
            sim.step(&[spawn(&s, PLAYER, "NAIRON", 2, 2)]).unwrap();
            let provider = unit(&sim, &s, "NAIRON");
            place(&mut sim, &s, provider, 10, 15);
            assert_eq!(charge(&sim, &s, PLAYER, "NAIRONCharge"), 0);
            continue;
        }
        let blueprint = order(&mut sim, &s, yard, "BuildNAIRON", "NAIRON");
        assert_eq!(charge(&sim, &s, PLAYER, "NAIRONCharge"), 0);
        request(&mut sim, &s, yard, "BuildNAIRON");
        assert!(sim.production_queue(yard).is_empty());
        assert_eq!(cash - funds(&sim, &s), 2500);
        place(&mut sim, &s, blueprint, 10, 15);
        request(&mut sim, &s, yard, "BuildNAIRON");
        assert!(sim.production_queue(yard).is_empty());
        assert_eq!(charge(&sim, &s, PLAYER, "NAIRONCharge"), 1);
    }
}

#[test]
fn chrono_preserves_offsets_and_only_moves_available_members_at_confirmation() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 0, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, "AMCV", 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, "AMCV");
        request(&mut sim, &s, mcv, "Deploy");
        sim.step(&[
            spawn(&s, PLAYER, "GACSPH", 2, 2),
            Command::AddCounter {
                target: ScopeTarget::House(PLAYER),
                counter: s.counter("PowerSupply").unwrap(),
                delta: 200,
            },
        ])
        .unwrap();
        let device = unit(&sim, &s, "GACSPH");
        place(&mut sim, &s, device, 15, 10);
        tick(&mut sim, 6300);
        let stock = |sim: &Sim| charge(sim, &s, PLAYER, "GACSPHCharge");
        assert_eq!(stock(&sim), 2);
        dispatch(&mut sim, &s, "ChronoSphereSpecial");
        let subject = engine_sim::AbilityCaster::House(PLAYER);
        let old = sim.cast_sessions(subject)[0].id;
        request(&mut sim, &s, device, "TogglePower");
        assert!(sim.cast_sessions(subject).is_empty());
        request(&mut sim, &s, device, "TogglePower");
        sim.step(&[Command::SelectAbilityTarget {
            house: PLAYER,
            caster: subject,
            cast: old,
            attempt: 0,
            stage: 1,
            target: AbilityTarget::Cell(CellCoord { x: 24, y: 22 }),
        }])
        .unwrap();
        assert_eq!(stock(&sim), 2);
        dispatch(&mut sim, &s, "ChronoSphereSpecial");
        assert_eq!(stock(&sim), 2);
        sim.step(&[
            spawn(&s, PLAYER, "GTNK", 28, 22),
            spawn(&s, PLAYER, "HTNK", 29, 22),
            spawn(&s, PLAYER, "E2", 27, 23),
            spawn(&s, PLAYER, "FV", 23, 22),
        ])
        .unwrap();
        let caster = engine_sim::AbilityCaster::House(PLAYER);
        let cast = sim.cast_sessions(caster)[0].id;
        let choose = Command::SelectAbilityTarget {
            house: PLAYER,
            caster,
            cast,
            attempt: 0,
            stage: 1,
            target: AbilityTarget::Cell(CellCoord { x: 22, y: 22 }),
        };
        sim.step(&[choose]).unwrap();
        assert_eq!(stock(&sim), 1, "{:?}", sim.diagnostics());
        assert_eq!(
            sim.position(unit(&sim, &s, "GTNK")).unwrap().cell_floor(),
            CellCoord { x: 22, y: 22 }
        );
        assert_eq!(
            sim.position(unit(&sim, &s, "HTNK")).unwrap().cell_floor(),
            CellCoord { x: 29, y: 22 }
        );
        assert!(find(&sim, &s, "E2").is_empty());
    }
}

#[test]
fn mutation_is_tied_to_a_lethal_hit_then_delayed_at_the_original_cell() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 9, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, "PCV");
        request(&mut sim, &s, mcv, "DeployYard");
        sim.step(&[
            spawn(&s, PLAYER, "YAGNTC", 2, 2),
            Command::AddCounter {
                target: ScopeTarget::House(PLAYER),
                counter: s.counter("PowerSupply").unwrap(),
                delta: 200,
            },
        ])
        .unwrap();
        let device = unit(&sim, &s, "YAGNTC");
        place(&mut sim, &s, device, 15, 10);
        tick(&mut sim, 4500);
        sim.step(&[
            spawn(&s, HouseId(1), "E2", 28, 22),
            spawn(&s, PLAYER, "HTNK", 29, 22),
            spawn(&s, PLAYER, "GI", 34, 22),
        ])
        .unwrap();
        let victim = sim
            .entities()
            .find(|&e| sim.template(e) == s.template("E2"))
            .unwrap();
        assert_eq!(sim.owner(victim), Some(HouseId(1)));
        let hull = unit(&sim, &s, "HTNK");
        let far = unit(&sim, &s, "GI");
        let before = sim.health(hull);
        dispatch(&mut sim, &s, "GeneticConverterSpecial");
        assert_eq!(
            charge(&sim, &s, PLAYER, "YAGNTCCharge"),
            1,
            "{:?}",
            sim.diagnostics()
        );
        assert!(sim.health(victim).is_none(), "{:?}", sim.diagnostics());
        assert_eq!(sim.health(hull), before);
        assert!(sim.health(far).is_some());
        assert_eq!(
            find(&sim, &s, "MutationPod").len(),
            1,
            "{:?}",
            sim.diagnostics()
        );
        tick(&mut sim, 59);
        assert!(find(&sim, &s, "BRUTE").is_empty());
        tick(&mut sim, 1);
        let brute = unit(&sim, &s, "BRUTE");
        assert_ne!(brute, victim);
        assert_eq!(sim.owner(brute), Some(PLAYER));
        assert_eq!(
            sim.position(brute).unwrap().cell_floor(),
            CellCoord { x: 28, y: 22 }
        );
        assert!(find(&sim, &s, "MutationPod").is_empty());
    }
}

fn strategic_site(sim: &mut Sim, s: &Symbols, id: &str) -> EntityId {
    let (mcv, deploy, yard, lab) = match id {
        "YAPPET" => ("PCV", "DeployYard", "YACNST", "YATECH"),
        "GAWEAT" => ("AMCV", "Deploy", "GACNST", "GATECH"),
        "NAMISL" => ("SMCV", "DeploySoviet", "NACNST", "NATECH"),
        _ => unreachable!(),
    };
    sim.step(&[spawn(s, PLAYER, mcv, 11, 11)]).unwrap();
    request(sim, s, unit(sim, s, mcv), deploy);
    let factory = unit(sim, s, yard);
    let build = format!("Build{id}");
    request(sim, s, factory, &build);
    assert!(sim.production_queue(factory).is_empty());
    sim.step(&[
        spawn(s, PLAYER, lab, 2, 2),
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("PowerSupply").unwrap(),
            delta: 500,
        },
    ])
    .unwrap();
    place(sim, s, unit(sim, s, lab), 15, 10);
    let before = funds(sim, s);
    let site = order(sim, s, factory, &build, id);
    assert_eq!(before - funds(sim, s), 5000);
    place(sim, s, site, 10, 15);
    let stock = format!("{id}Charge");
    tick(sim, 8999);
    assert_eq!(charge(sim, s, PLAYER, &stock), 1);
    tick(sim, 1);
    assert_eq!(charge(sim, s, PLAYER, &stock), 2);
    site
}

fn charged_strike(side: u32, name: &str) -> (Match, Symbols, EntityId) {
    let inputs = inputs();
    let s = inputs[0].symbols.clone();
    let sims = inputs.map(|input| {
        let (mut sim, symbols) = match_with(input, side, 10000, &[]);
        strategic_site(&mut sim, &symbols, name);
        sim
    });
    let mut m = Match { sims, frame: 0 };
    m.check();
    for (sim, workers) in m.sims.iter_mut().zip([1, 4, 8]) {
        assert!(sim.set_simulation_workers(workers));
        sim.set_presentation_enabled(workers == 4);
    }
    let site = unit(&m.sims[0], &s, name);
    (m, s, site)
}

fn fire(m: &mut Match, s: &Symbols, caster: engine_sim::AbilityCaster, ability: &str) {
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster,
        ability: s.ability(ability).unwrap(),
    }]);
    let sim = &m.sims[0];
    let cast = sim
        .cast_sessions(caster)
        .first()
        .unwrap_or_else(|| panic!("{:?}", sim.diagnostics()))
        .id;
    m.step(&[Command::SelectAbilityTarget {
        house: PLAYER,
        caster,
        cast,
        attempt: 0,
        stage: 0,
        target: AbilityTarget::Cell(CellCoord { x: 28, y: 22 }),
    }]);
}

#[test]
fn dominator_claims_survivors_after_damage_but_not_the_outer_ring() {
    let (mut m, s, _) = charged_strike(9, "YAPPET");
    m.step(&[
        spawn(&s, HouseId(1), "AMCV", 28, 22),
        spawn(&s, HouseId(1), "SMCV", 30, 22),
    ]);
    let enemy = |name: &str| {
        m.sims[0]
            .entities()
            .find(|&e| m.sims[0].template(e) == s.template(name))
            .unwrap()
    };
    let near = enemy("AMCV");
    let far = enemy("SMCV");
    fire(
        &mut m,
        &s,
        engine_sim::AbilityCaster::House(PLAYER),
        "PsychicDominatorSpecial",
    );
    assert_eq!(
        charge(&m.sims[0], &s, PLAYER, "YAPPETCharge"),
        1,
        "{:?}",
        m.sims[0].diagnostics()
    );
    assert!(m.sims[0].has_tag(ScopeTarget::Global, s.tag("PsychicBusy").unwrap()));
    m.until(m.frame + 12);
    assert_eq!(m.sims[0].owner(near), Some(HouseId(1)));
    m.step(&[]);
    assert_eq!(
        m.sims[0].owner(near),
        Some(PLAYER),
        "{:?}",
        m.sims[0].diagnostics()
    );
    assert_eq!(m.sims[0].owner(far), Some(HouseId(1)));
    m.until(m.frame + 47);
    assert!(!m.sims[0].has_tag(ScopeTarget::Global, s.tag("PsychicBusy").unwrap()));
    assert!(find(&m.sims[0], &s, "DominatorRing").is_empty());
}

#[test]
fn weather_has_separate_warning_activity_and_cloud_drain() {
    let (mut m, s, _) = charged_strike(0, "GAWEAT");
    m.step(&[spawn(&s, PLAYER, "AMCV", 28, 22)]);
    let target = unit(&m.sims[0], &s, "AMCV");
    let hp = m.sims[0].health(target).unwrap().0;
    fire(
        &mut m,
        &s,
        engine_sim::AbilityCaster::House(PLAYER),
        "LightningStormSpecial",
    );
    assert_eq!(
        charge(&m.sims[0], &s, PLAYER, "GAWEATCharge"),
        1,
        "{:?}",
        m.sims[0].diagnostics()
    );
    let tag = |world: &Sim, name: &str| world.has_tag(ScopeTarget::Global, s.tag(name).unwrap());
    assert!(tag(&m.sims[0], "WeatherBusy"));
    m.until(m.frame + 249);
    assert!(find(&m.sims[0], &s, "StormCloud").is_empty());
    assert!(!tag(&m.sims[0], "RadarBlackout"));
    m.step(&[]);
    assert!(
        tag(&m.sims[0], "RadarBlackout"),
        "{:?}",
        m.sims[0].diagnostics()
    );
    let mut first = Vec::new();
    for dt in 250..431 {
        if first.len() < 6 {
            for e in find(&m.sims[0], &s, "StormCloud") {
                if !first.iter().any(|&(id, _, _)| id == e) {
                    first.push((e, dt, m.sims[0].position(e).unwrap().cell_floor()));
                }
            }
        }
        if dt > 250 && dt % 5 == 0 {
            let cells: Vec<_> = find(&m.sims[0], &s, "StormCloud")
                .into_iter()
                .map(|id| m.sims[0].position(id).unwrap().cell_floor())
                .collect();
            let center = CellCoord { x: 28, y: 22 };
            let expected = (dt / 10 - 25).min(6);
            assert_eq!(
                cells.iter().filter(|&&p| p == center).count() as u64,
                expected
            );
            for (i, a) in cells.iter().enumerate() {
                for b in &cells[..i] {
                    if *a != center || *b != center {
                        assert!(
                            a.x.abs_diff(b.x) + a.y.abs_diff(b.y) >= 3,
                            "{dt}: {cells:?}"
                        );
                    }
                }
            }
        }
        if dt == 279 {
            assert_eq!(m.sims[0].health(target).unwrap().0, hp);
        }
        if dt == 285 {
            let pulse = s.template("StormBolt").unwrap();
            for (idx, sim) in m.sims.iter().enumerate() {
                let emitted=sim.presentation_events().iter().filter(|e|matches!(e,engine_sim::PresentationEvent::Emitted{template,..} if *template==pulse)).count();
                assert_eq!(emitted, usize::from(idx == 1));
            }
        }
        if dt == 290 {
            assert!(
                m.sims[0].health(target).is_none_or(|(v, _)| v <= hp - 250),
                "{:?} {:?}",
                first,
                m.sims[0].diagnostics()
            );
        }
        m.step(&[]);
    }
    assert_eq!(
        first
            .iter()
            .map(|(_, dt, c)| (*dt, c.x, c.y))
            .collect::<Vec<_>>(),
        [
            (255, 25, 25),
            (260, 28, 22),
            (260, 32, 27),
            (265, 30, 18),
            (270, 28, 22),
            (270, 28, 25)
        ]
    );
    assert!(!tag(&m.sims[0], "RadarBlackout"));
    assert!(tag(&m.sims[0], "WeatherBusy"));
    m.until(m.frame + 59);
    assert!(!tag(&m.sims[0], "WeatherBusy"));
    for name in ["StormOrigin", "StormCloud", "StormBolt"] {
        assert!(find(&m.sims[0], &s, name).is_empty());
    }
}

#[test]
fn silo_launch_survives_loss_of_its_source_and_hits_once() {
    let (mut m, s, site) = charged_strike(5, "NAMISL");
    m.step(&[spawn(&s, PLAYER, "AMCV", 28, 22)]);
    let target = unit(&m.sims[0], &s, "AMCV");
    let hp = m.sims[0].health(target).unwrap().0;
    fire(&mut m, &s, site.into(), "NukeSpecial");
    assert_eq!(
        charge(&m.sims[0], &s, PLAYER, "NAMISLCharge"),
        1,
        "{:?}",
        m.sims[0].diagnostics()
    );
    let ascent = unit(&m.sims[0], &s, "NuclearAscent");
    let origin = m.sims[0].position(ascent).unwrap();
    m.step(&[Command::Despawn { entity: site }]);
    m.until(m.frame + 187);
    assert_eq!(m.sims[0].position(ascent), Some(origin));
    assert!(m.sims[0].projectile_altitude(ascent).unwrap() > SimFixed::from_int(75));
    assert!(find(&m.sims[0], &s, "NuclearPayload").is_empty());
    m.until(m.frame + 2);
    assert!(
        m.sims[0].position(ascent).is_none(),
        "{:?}",
        m.sims[0].diagnostics()
    );
    let missile = unit(&m.sims[0], &s, "NuclearPayload");
    let aim = m.sims[0].position(target).unwrap().cell_floor();
    assert_eq!(m.sims[0].position(missile).unwrap().cell_floor(), aim);
    assert!(m.sims[0].projectile_altitude(missile).unwrap() >= SimFixed::from_int(78));
    m.until(m.frame + 810);
    assert_eq!(m.sims[0].position(missile).unwrap().cell_floor(), aim);
    assert_eq!(m.sims[0].health(target).unwrap().0, hp);
    m.until(m.frame + 2);
    assert!(
        m.sims[0].position(missile).is_none(),
        "{:?}",
        m.sims[0].diagnostics()
    );
    assert_eq!(
        find(&m.sims[0], &s, "NuclearFlash").len(),
        1,
        "{:?}",
        m.sims[0].diagnostics()
    );
    assert!(m.sims[0].health(target).is_none_or(|(v, _)| v <= hp - 600));
    m.until(m.frame + 20);
    assert!(find(&m.sims[0], &s, "NuclearFlash").is_empty());
    let field = engine_schema::CellFieldId(
        s.iter()
            .find(|i| i.kind == RuleKind::CellField && i.name == "Radiation")
            .unwrap()
            .id,
    );
    let world = &m.sims[0];
    assert_eq!(world.active_field_sites(), 1);
    assert_eq!(world.field_level(aim, field), 500);
    let edge = CellCoord {
        x: aim.x + 10,
        ..aim
    };
    let outside = CellCoord {
        x: aim.x + 11,
        ..aim
    };
    assert!((1..500).contains(&world.field_level(edge, field)));
    assert_eq!(world.field_level(outside, field), 0);
    m.until(m.frame + 71);
    assert_eq!(m.sims[0].field_level(aim, field), 400);
    m.until(m.frame + 409);
    assert_eq!(m.sims[0].active_field_sites(), 0);
    assert_eq!(m.sims[0].field_level(aim, field), 0);
}
