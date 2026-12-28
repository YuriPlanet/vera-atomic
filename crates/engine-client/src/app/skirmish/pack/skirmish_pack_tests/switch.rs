// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::mechanics::request;
use super::*;
use engine_schema::QueueManagerId;
use engine_sim::Sim;

pub(super) const FACTORY_SWITCHES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/scenarios/skirmish-pack/testing/switchable-factories.ini"
));

fn demand(sim: &Sim, s: &engine_schema::Symbols, owner: HouseId) -> i64 {
    sim.counter(
        ScopeTarget::House(owner),
        s.counter("Power_Demand").unwrap(),
    )
    .unwrap()
}

#[test]
fn skirmish_pack_pick_self_tools_match_authoritative_admission() {
    let (compiled, path) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let panel = Sidebar::new(
        SidebarConfig::compile(
            "sidebar.ini",
            &crate::ini::read_bundle(&path.join("sidebar.ini"), 1024 * 1024).unwrap(),
            &compiled.rules,
            s,
        )
        .unwrap(),
    );
    for name in [
        "Structure_Repair",
        "Structure_Sell",
        "Structure_TogglePower",
    ] {
        let role = TacticalAbility::pick(name).unwrap();
        assert_eq!(
            panel
                .tactical_bindings(role)
                .iter()
                .map(|&(_, a)| a)
                .collect::<Vec<_>>(),
            [s.ability(name).unwrap()]
        );
    }
    let toggle = s.ability("Structure_TogglePower").unwrap();
    let eligible = [
        "AMRADR",
        "GADEPT",
        "NASAM",
        "ATESLA",
        "GAGAP",
        "GASPYSAT",
        "GTGCAN",
        "GAROBO",
        "NARADR",
        "NADEPT",
        "NAFLAK",
        "GACSPH",
        "YAGNTC",
        "NAIRON",
        "GAWEAT",
        "NAMISL",
        "YAPPET",
        "YAPSYT",
        "TESLA",
        "NAPSIS",
        "YAGRND",
        "YAGGUN",
        "NAPSIS_OnMap",
        "NAPSYB",
    ];
    assert_eq!(
        compiled
            .rules
            .templates()
            .iter()
            .filter(|t| t.abilities.contains(&toggle))
            .count(),
        eligible.len()
    );
    for n in [
        "GAPILE", "NAHAND", "YABRCK", "GAWEAP", "NAWEAP", "YAWEAP", "GAYARD", "NAYARD", "YAYARD",
        "GAAIRC", "GATECH", "NATECH", "YATECH",
    ] {
        let t = &compiled.rules.templates()[s.template(n).unwrap().0 as usize];
        assert!(!t.abilities.contains(&toggle), "{n}");
    }
    for n in eligible {
        let t = &compiled.rules.templates()[s.template(n).unwrap().0 as usize];
        assert!(t.abilities.contains(&toggle), "{n}");
    }
    let mut sim = flat_skirmish_sim(&compiled, 2);
    let yard = spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    let plant = place_building(&mut sim, s, "GAPOWR", PLAYER, 10, 15);
    let site = place_building(&mut sim, s, "NASAM", PLAYER, 15, 10);
    let locked = place_building(&mut sim, s, "GAPILE", PLAYER, 6, 10);
    let pending = spawn_template(&mut sim, s, "AMRADR", PLAYER, 15, 15);
    let before = sim.state_hash();
    for _ in 0..10 {
        for id in [yard, plant, pending, locked] {
            assert_eq!(
                sim.observe_ability_admission(PLAYER, id, toggle, &mut 4096),
                Ok(false)
            );
        }
        assert_eq!(
            sim.observe_ability_admission(PLAYER, site, toggle, &mut 4096),
            Ok(true)
        );
        assert_eq!(
            sim.observe_ability_admission(PLAYER, site, toggle, &mut 0),
            Err(engine_sim::UiObservationError::BudgetExceeded)
        );
        assert!(
            sim.observe_ability_admission(HouseId(1), site, toggle, &mut 4096)
                .is_err()
        );
        for (name, ready) in [("Structure_Repair", false), ("Structure_Sell", true)] {
            assert_eq!(
                sim.observe_ability_admission(PLAYER, site, s.ability(name).unwrap(), &mut 4096),
                Ok(ready)
            );
        }
    }
    assert_eq!(sim.state_hash(), before);
    let installed = demand(&sim, s, PLAYER);
    assert_eq!(installed, 60);
    sim.step(&[
        request(s, locked, "Structure_TogglePower"),
        request(s, pending, "Structure_TogglePower"),
        request(s, plant, "Structure_TogglePower"),
    ])
    .unwrap();
    assert_eq!(demand(&sim, s, PLAYER), installed);
    assert!(!sim.has_tag(ScopeTarget::Entity(locked), s.tag("Power_Off").unwrap()));
}

#[test]
fn factory_switch_opt_in_holds_one_order_rejects_new_orders_and_resumes_once() {
    let compiled = compile_extra(&[("factory-switches.ini", FACTORY_SWITCHES)]);
    let s = &compiled.symbols;
    let mut sim = flat_skirmish_sim(&compiled, 2);
    spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    place_building(&mut sim, s, "GAPOWR", PLAYER, 10, 15);
    let factory = place_building(&mut sim, s, "GAPILE", PLAYER, 15, 10);
    let cash = s.counter("Economy_Credits").unwrap();
    let owner = ScopeTarget::House(PLAYER);
    sim.step(&[Command::AddCounter {
        target: owner,
        counter: cash,
        delta: 2000,
    }])
    .unwrap();
    let start = sim.counter(owner, cash).unwrap();
    let q = QueueManagerId(named_id(
        s,
        RuleKind::QueueManager,
        "QueueManager_InfantryQueue",
    ));
    sim.step(&[request(s, factory, "E1_Train")]).unwrap();
    let order = sim.house_production_queue(PLAYER, q)[0].id;
    for _ in 0..21 {
        sim.step(&[]).unwrap();
    }
    sim.step(&[request(s, factory, "Structure_TogglePower")])
        .unwrap();
    let balance = sim.counter(owner, cash);
    assert_eq!(demand(&sim, s, PLAYER), 0);
    assert!(sim.has_tag(ScopeTarget::Entity(factory), s.tag("Power_Off").unwrap()));
    assert_eq!(
        sim.observe_ability_admission(PLAYER, factory, s.ability("E1_Train").unwrap(), &mut 4096),
        Ok(false)
    );
    sim.step(&[request(s, factory, "E1_Train")]).unwrap();
    for _ in 0..140 {
        sim.step(&[]).unwrap();
    }
    let queue = sim.house_production_queue(PLAYER, q);
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0].id, order);
    assert_eq!(sim.counter(owner, cash), balance);
    sim.step(&[request(s, factory, "Structure_TogglePower")])
        .unwrap();
    assert_eq!(demand(&sim, s, PLAYER), 10);
    for _ in 0..100 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.house_production_queue(PLAYER, q).is_empty());
    assert_eq!(sim.counter(owner, cash), Some(start - 200));
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == s.template("E1"))
            .count(),
        1
    );
}

#[test]
fn skirmish_pack_switch_radar_drops_only_last_service_and_selling_never_debits_twice() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    for (name, side) in [("AMRADR", 0), ("GAAIRC", 1), ("NARADR", 5), ("NAPSIS", 9)] {
        let mut sim = skirmish_with_side(&compiled, 2, side);
        spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
        place_building(&mut sim, s, "GAPOWR", PLAYER, 10, 15);
        let a = place_building(&mut sim, s, name, PLAYER, 15, 10);
        let b = place_building(&mut sim, s, name, PLAYER, 10, 6);
        assert_eq!(demand(&sim, s, PLAYER), 100);
        assert!(sim.radar_enabled(PLAYER), "{name}");
        if name == "GAAIRC" {
            sim.step(&[
                request(s, a, "Structure_TogglePower"),
                request(s, b, "Structure_TogglePower"),
            ])
            .unwrap();
            assert_eq!(demand(&sim, s, PLAYER), 100);
            assert!(sim.radar_enabled(PLAYER));
            sim.step(&[request(s, b, "Structure_Sell")]).unwrap();
            assert!(sim.radar_enabled(PLAYER));
            sim.step(&[request(s, a, "Structure_Sell")]).unwrap();
            assert!(!sim.radar_enabled(PLAYER));
            assert_eq!(demand(&sim, s, PLAYER), 0);
            continue;
        }
        sim.step(&[request(s, a, "Structure_TogglePower")]).unwrap();
        assert!(sim.radar_enabled(PLAYER));
        assert_eq!(demand(&sim, s, PLAYER), 50);
        sim.step(&[request(s, b, "Structure_TogglePower")]).unwrap();
        assert!(!sim.radar_enabled(PLAYER));
        assert_eq!(demand(&sim, s, PLAYER), 0);
        sim.step(&[request(s, a, "Structure_TogglePower")]).unwrap();
        assert!(sim.radar_enabled(PLAYER));
        sim.step(&[request(s, b, "Structure_Sell")]).unwrap();
        assert!(!sim.is_alive(b));
        assert_eq!(demand(&sim, s, PLAYER), 50);
        sim.step(&[request(s, a, "Structure_Sell")]).unwrap();
        assert!(!sim.radar_enabled(PLAYER));
        assert_eq!(demand(&sim, s, PLAYER), 0);
    }
}

#[test]
fn skirmish_pack_switch_releases_helpers_and_does_not_suppress_other_buildings() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    for (root_name, helper_name) in [("TESLA", "SHK"), ("ATESLA", "ATESLA")] {
        let mut sim = flat_skirmish_sim(&compiled, 2);
        spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
        place_building(&mut sim, s, "NAPOWR", PLAYER, 10, 15);
        let root = place_building(&mut sim, s, root_name, PLAYER, 15, 10);
        let switched = if helper_name == "SHK" {
            spawn_template(&mut sim, s, helper_name, PLAYER, 15, 11);
            root
        } else {
            let helper = place_building(&mut sim, s, helper_name, PLAYER, 10, 7);
            spawn_template(&mut sim, s, "SMCV", HouseId(1), 21, 10);
            helper
        };
        for _ in 0..10 {
            sim.step(&[]).unwrap();
            if sim.contributors(root) == Some(1) {
                break;
            }
        }
        assert_eq!(sim.contributors(root), Some(1), "before {root_name}");
        sim.step(&[request(s, switched, "Structure_TogglePower")])
            .unwrap();
        for _ in 0..5 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.contributors(root), Some(0), "after {root_name}");
        sim.step(&[request(s, switched, "Structure_TogglePower")])
            .unwrap();
        for _ in 0..5 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.contributors(root), Some(1), "restored {root_name}");
    }
}

#[test]
fn skirmish_pack_switch_off_captured_and_destroyed_load() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    for capture in [true, false] {
        let mut sim = flat_skirmish_sim(&compiled, 2);
        let enemy = HouseId(1);
        spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
        place_building(&mut sim, s, "GAPILE", PLAYER, 10, 15);
        let radar = place_building(&mut sim, s, "NARADR", PLAYER, 15, 10);
        let toggle = request(s, radar, "Structure_TogglePower");
        sim.step(&[toggle.clone(), toggle]).unwrap();
        // A duplicate command may cancel the first or be denied as busy. Never debit twice.
        if !sim.has_tag(ScopeTarget::Entity(radar), s.tag("Power_Off").unwrap()) {
            assert_eq!(demand(&sim, s, PLAYER), 60);
            sim.step(&[request(s, radar, "Structure_TogglePower")])
                .unwrap();
        }
        assert_eq!(demand(&sim, s, PLAYER), 10);
        if capture {
            let eng = spawn_template(&mut sim, s, "ENGINEER", enemy, 17, 10);
            let ability = s.ability("Engineer_Capture").unwrap();
            sim.step(&[Command::RequestAbility {
                house: enemy,
                caster: eng.into(),
                ability,
            }])
            .unwrap();
            let cast = sim.cast_sessions(eng)[0].id;
            sim.step(&[Command::SelectAbilityTarget {
                stage: 0,
                attempt: 0,
                house: enemy,
                caster: eng.into(),
                cast,
                target: AbilityTarget::Entity(radar),
            }])
            .unwrap();
            for _ in 0..25 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(sim.owner(radar), Some(enemy));
            assert_eq!(demand(&sim, s, enemy), 50);
            assert!(!sim.has_tag(ScopeTarget::Entity(radar), s.tag("Power_Off").unwrap()));
        } else {
            let unit = spawn_template(&mut sim, s, "HTNK", enemy, 19, 10);
            sim.step(&[Command::Attack {
                house: enemy,
                entities: vec![unit],
                target: radar,
            }])
            .unwrap();
            for _ in 0..1400 {
                sim.step(&[]).unwrap();
                if !sim.is_alive(radar) {
                    break;
                }
            }
            assert!(!sim.is_alive(radar));
            assert_eq!(demand(&sim, s, enemy), 0);
        }
        assert_eq!(demand(&sim, s, PLAYER), 10);
    }
}
