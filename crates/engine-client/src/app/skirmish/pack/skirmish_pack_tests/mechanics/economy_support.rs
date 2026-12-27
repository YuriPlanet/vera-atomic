// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::QueueManagerId;

fn funds(sim: &engine_sim::Sim, s: &engine_schema::Symbols) -> i64 {
    sim.counter(
        ScopeTarget::House(PLAYER),
        s.counter("Economy_Credits").unwrap(),
    )
    .unwrap()
}

fn deliver_for_test(compiled: &engine_schema::Compilation, purifiers: u8, split: bool) -> i64 {
    let s = &compiled.symbols;
    let mut sim = flat_skirmish_sim(compiled, 2);
    spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    place_building(&mut sim, s, "GAREFN", PLAYER, 15, 10);
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    let free: Vec<_> = sim
        .entities()
        .filter(|&id| sim.template(id) == s.template("CMIN"))
        .map(|entity| Command::Despawn { entity })
        .collect();
    sim.step(&free).unwrap();
    for index in 0..purifiers {
        let purifier = place_building(&mut sim, s, "GAOREP", PLAYER, 10 + i32::from(index) * 4, 14);
        assert_eq!(
            sim.is_blueprint_pending(purifier),
            Some(false),
            "GAOREP placement"
        );
    }
    sim.step(&[]).unwrap();
    let miner = spawn_template(&mut sim, s, "CMIN", PLAYER, 3, 5);
    let cargo = s.counter("Counter_ChronoOre").unwrap();
    let target = ScopeTarget::Entity(miner);
    let before = funds(&sim, s);
    let mut remaining = 4;
    while remaining > 0 {
        let batch = if split { 1 } else { remaining };
        sim.step(&[Command::AddCounter {
            target,
            counter: cargo,
            delta: batch,
        }])
        .unwrap();
        remaining -= batch;
        for _ in 0..1500 {
            sim.step(&[]).unwrap();
            if sim.counter(target, cargo) == Some(0) {
                break;
            }
        }
        assert_eq!(sim.counter(target, cargo), Some(0));
    }
    funds(&sim, s) - before
}

#[test]
fn skirmish_pack_ore_purifier_scales_actual_deliveries_and_split_carry() {
    let (compiled, _) = compile_skirmish_pack();
    assert_eq!(deliver_for_test(&compiled, 0, false), 100);
    assert_eq!(deliver_for_test(&compiled, 1, false), 125);
    assert_eq!(deliver_for_test(&compiled, 1, true), 125);
    assert_eq!(deliver_for_test(&compiled, 2, false), 150);
}

#[test]
fn skirmish_pack_industrial_plant_discounts_future_orders_and_sale_restores_price() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = skirmish_with_side(&compiled, 2, 5);
    spawn_template(&mut sim, s, "NACNST", PLAYER, 10, 10);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(PLAYER),
        counter: s.counter("Economy_Credits").unwrap(),
        delta: 10000,
    }])
    .unwrap();
    let power1 = place_building(&mut sim, s, "NAPOWR", PLAYER, 14, 10);
    let power2 = place_building(&mut sim, s, "NAPOWR", PLAYER, 14, 12);
    let factory = place_building(&mut sim, s, "NAWEAP", PLAYER, 10, 14);
    assert_eq!(sim.is_blueprint_pending(power1), Some(false), "power1");
    assert_eq!(sim.is_blueprint_pending(power2), Some(false), "power2");
    assert_eq!(sim.is_blueprint_pending(factory), Some(false), "factory");
    let queue = QueueManagerId(named_id(
        s,
        RuleKind::QueueManager,
        "QueueManager_VehicleQueue",
    ));
    let start_funds = funds(&sim, s);

    sim.step(&[request(s, factory, "HTNK_Train")]).unwrap();
    sim.step(&[]).unwrap();
    let plant = place_building(&mut sim, s, "NAINDP", PLAYER, 5, 10);
    assert_eq!(
        sim.is_blueprint_pending(plant),
        Some(false),
        "NAINDP placement"
    );
    sim.step(&[]).unwrap();
    assert!(sim.has_tag(
        ScopeTarget::Entity(plant),
        s.tag("Structure_IndustrialPlantActive").unwrap()
    ));
    sim.step(&[request(s, factory, "HTNK_Train")]).unwrap();
    for _ in 0..2200 {
        sim.step(&[]).unwrap();
        if sim.house_production_queue(PLAYER, queue).is_empty()
            && sim
                .entities()
                .filter(|&id| sim.template(id) == s.template("HTNK"))
                .count()
                == 2
        {
            break;
        }
    }
    assert!(sim.house_production_queue(PLAYER, queue).is_empty());
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == s.template("HTNK"))
            .count(),
        2
    );
    assert_eq!(start_funds - funds(&sim, s), 900 + 675);

    sim.step(&[request(s, plant, "Structure_Sell")]).unwrap();
    sim.step(&[]).unwrap();
    assert!(!sim.has_tag(
        ScopeTarget::Entity(plant),
        s.tag("Structure_IndustrialPlantActive").unwrap()
    ));
    let after_sale = funds(&sim, s);
    sim.step(&[request(s, factory, "HTNK_Train")]).unwrap();
    for _ in 0..1400 {
        sim.step(&[]).unwrap();
        if sim.house_production_queue(PLAYER, queue).is_empty()
            && sim
                .entities()
                .filter(|&id| sim.template(id) == s.template("HTNK"))
                .count()
                == 3
        {
            break;
        }
    }
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == s.template("HTNK"))
            .count(),
        3
    );
    assert_eq!(after_sale - funds(&sim, s), 900);
}

#[test]
fn skirmish_pack_spy_satellite_needs_power_to_explore_and_radar_reopens() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = flat_skirmish_sim(&compiled, 2);
    spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    let sat = place_building(&mut sim, s, "GASPYSAT", PLAYER, 14, 10);
    assert_eq!(
        sim.is_blueprint_pending(sat),
        Some(false),
        "GASPYSAT placement"
    );
    sim.step(&[]).unwrap();
    let far = CellCoord { x: 30, y: 30 };
    let radar =
        engine_schema::ConditionId(named_id(s, RuleKind::Condition, "Match_RadarAvailable"));
    assert_eq!(
        sim.fog_at(PLAYER, far),
        Some(engine_sim::FogCell::Unexplored)
    );
    assert!(
        !sim.observe_entity_condition(PLAYER, sat, radar, &mut 4096)
            .unwrap()
    );

    place_building(&mut sim, s, "GAPOWR", PLAYER, 14, 14);
    for _ in 0..130 {
        sim.step(&[]).unwrap();
    }
    assert_ne!(
        sim.fog_at(PLAYER, far),
        Some(engine_sim::FogCell::Unexplored)
    );
    assert!(
        sim.observe_entity_condition(PLAYER, sat, radar, &mut 4096)
            .unwrap()
    );
    sim.step(&[request(s, sat, "Structure_TogglePower")])
        .unwrap();
    assert!(
        !sim.observe_entity_condition(PLAYER, sat, radar, &mut 4096)
            .unwrap()
    );
}

// These tests distinguish loss of live sight from loss of explored terrain.
fn dynamic_fog_pack() -> engine_schema::Compilation {
    compile_extra(&[("dynamic-fog.ini", "[FogOfWar]\nMode=ShroudAndFog\n")])
}

#[test]
fn skirmish_pack_spy_sat_full_sight_is_overridden_by_power_and_gap_generator() {
    let compiled = dynamic_fog_pack();
    let s = &compiled.symbols;
    let mut sim = flat_skirmish_sim(&compiled, 2);
    spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    let plant = place_building(&mut sim, s, "GAPOWR", PLAYER, 14, 14);
    let sat = place_building(&mut sim, s, "GASPYSAT", PLAYER, 14, 10);
    assert_eq!(sim.is_blueprint_pending(sat), Some(false));
    let far = CellCoord { x: 30, y: 10 };
    let covered = CellCoord { x: 27, y: 24 };
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.fog_at(PLAYER, far),
        Some(engine_sim::FogCell::Visible),
        "powered satellite provides persistent full-map sight"
    );
    assert_eq!(
        sim.fog_at(PLAYER, covered),
        Some(engine_sim::FogCell::Visible)
    );

    let _enemy_yard = spawn_template(&mut sim, s, "GACNST", HouseId(1), 24, 20);
    let enemy_plant = place_building(&mut sim, s, "GAPOWR", HouseId(1), 28, 24);
    let gap = place_building(&mut sim, s, "GAGAP", HouseId(1), 24, 24);
    assert_eq!(sim.is_blueprint_pending(enemy_plant), Some(false));
    assert_eq!(sim.is_blueprint_pending(gap), Some(false));
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert_ne!(
        sim.fog_at(PLAYER, covered),
        Some(engine_sim::FogCell::Visible),
        "enemy gap generator overrides satellite sight locally"
    );
    assert_eq!(
        sim.fog_at(PLAYER, far),
        Some(engine_sim::FogCell::Visible),
        "cells outside the gap radius stay visible"
    );

    sim.step(&[Command::Despawn { entity: gap }]).unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.fog_at(PLAYER, covered),
        Some(engine_sim::FogCell::Visible),
        "removing the gap source restores the live satellite view"
    );

    sim.step(&[request(s, plant, "Structure_Sell")]).unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.fog_at(PLAYER, far),
        Some(engine_sim::FogCell::Fog),
        "power loss ends live full-map sight without erasing exploration"
    );
}

#[test]
fn skirmish_pack_psychic_sensor_requires_both_power_and_actual_sight() {
    let compiled = dynamic_fog_pack();
    let s = &compiled.symbols;
    let mut sim = flat_skirmish_sim(&compiled, 2);
    spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    let sensor = place_building(&mut sim, s, "NAPSIS", PLAYER, 14, 10);
    assert_eq!(sim.is_blueprint_pending(sensor), Some(false));
    let inside = spawn_template(&mut sim, s, "SPY", HouseId(1), 27, 10);
    let outside = spawn_template(&mut sim, s, "SPY", HouseId(1), 30, 10);
    let inspect = |sim: &engine_sim::Sim, subject| {
        sim.visibility_access(PLAYER, subject, &mut 65_536).unwrap()
    };
    let unseen = |sim: &engine_sim::Sim, expected| {
        for subject in [inside, outside] {
            let cell = sim.position(subject).unwrap().cell_floor();
            assert_eq!(sim.fog_at(PLAYER, cell), Some(expected));
            let view = inspect(sim, subject);
            assert!(!view.visible);
            assert!(view.appearance.is_none());
        }
    };
    unseen(&sim, engine_sim::FogCell::Unexplored);
    place_building(&mut sim, s, "GAPOWR", PLAYER, 14, 14);
    for _ in 0..40 {
        sim.step(&[]).unwrap();
    }
    unseen(&sim, engine_sim::FogCell::Unexplored);

    let scout = spawn_template(&mut sim, s, "SMCV", PLAYER, 28, 12);
    let verify = |sim: &engine_sim::Sim, powered: bool| {
        for (subject, identified) in [(inside, powered), (outside, false)] {
            let view = inspect(sim, subject);
            assert!(view.visible);
            assert_eq!(view.identified, identified);
            let appearance = view.appearance.unwrap();
            assert_eq!(appearance.owner, Some(HouseId(1)));
            assert_eq!(
                Some(appearance.template),
                s.template(if identified { "SPY" } else { "E1" })
            );
        }
    };
    verify(&sim, true);
    for powered in [false, true] {
        sim.step(&[request(s, sensor, "Structure_TogglePower")])
            .unwrap();
        verify(&sim, powered);
    }
    sim.step(&[Command::Despawn { entity: scout }]).unwrap();
    for _ in 0..30 {
        sim.step(&[]).unwrap();
    }
    unseen(&sim, engine_sim::FogCell::Fog);
    spawn_template(&mut sim, s, "SMCV", PLAYER, 28, 12);
    verify(&sim, true);
    sim.step(&[request(s, sensor, "Structure_Sell")]).unwrap();
    assert!(!sim.is_alive(sensor));
    verify(&sim, false);
}

fn recycle_tank(sim: &mut engine_sim::Sim, s: &engine_schema::Symbols, grinder: EntityId) -> i64 {
    let tank = spawn_template(sim, s, "HTNK", PLAYER, 15, 13);
    let before = funds(sim, s);
    let ability = s.ability("Recycling_Enter").unwrap();
    assert_eq!(sim.context_cast(PLAYER, tank, grinder), Some(ability));
    sim.step(&[request(s, tank, "Recycling_Enter")]).unwrap();
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: tank.into(),
        cast: sim.cast_sessions(tank)[0].id,
        target: AbilityTarget::Entity(grinder),
    }])
    .unwrap();
    assert!(sim.is_alive(tank), "target selection only starts entry");
    for _ in 0..120 {
        assert_eq!(funds(sim, s), before, "no payout outside the grinder");
        sim.step(&[]).unwrap();
        if !sim.is_alive(tank) {
            return funds(sim, s) - before;
        }
    }
    panic!("grinder did not consume the tank: {:?}", sim.diagnostics());
}

#[test]
fn skirmish_pack_grinder_consumes_own_unit_and_pays_standard_price_once() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = flat_skirmish_sim(&compiled, 2);
    spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    let grinder = place_building(&mut sim, s, "YAGRND", PLAYER, 14, 10);
    assert_eq!(
        sim.is_blueprint_pending(grinder),
        Some(false),
        "YAGRND placement"
    );
    place_building(&mut sim, s, "GAPOWR", PLAYER, 14, 14);
    let before = funds(&sim, s);
    assert_eq!(recycle_tank(&mut sim, s, grinder), 900);
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(funds(&sim, s) - before, 900, "no duplicate payout");

    let rival = spawn_template(&mut sim, s, "HTNK", HouseId(1), 15, 13);
    let ability = s.ability("Recycling_Enter").unwrap();
    assert_ne!(sim.context_cast(HouseId(1), rival, grinder), Some(ability));
    sim.step(&[Command::RequestAbility {
        house: HouseId(1),
        caster: rival.into(),
        ability,
    }])
    .unwrap();
    if let Some(cast) = sim.cast_sessions(rival).first().map(|v| v.id) {
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(1),
            caster: rival.into(),
            cast,
            target: AbilityTarget::Entity(grinder),
        }])
        .unwrap();
    }
    for _ in 0..30 {
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.position(rival).is_some(),
        "rival cannot enter the grinder"
    );
    assert_eq!(funds(&sim, s) - before, 900, "rival boarding pays nothing");
}

#[test]
fn skirmish_pack_grinder_follows_industrial_discount_and_restores_on_sale() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = flat_skirmish_sim(&compiled, 2);
    spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    let grinder = place_building(&mut sim, s, "YAGRND", PLAYER, 14, 10);
    place_building(&mut sim, s, "GAPOWR", PLAYER, 14, 14);
    let plant = place_building(&mut sim, s, "NAINDP", PLAYER, 5, 10);
    assert_eq!(
        sim.is_blueprint_pending(grinder),
        Some(false),
        "YAGRND placement"
    );
    assert_eq!(
        sim.is_blueprint_pending(plant),
        Some(false),
        "NAINDP placement"
    );
    assert_eq!(recycle_tank(&mut sim, s, grinder), 675);
    sim.step(&[request(s, plant, "Structure_Sell")]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(recycle_tank(&mut sim, s, grinder), 900);
}

#[test]
fn skirmish_pack_tech_services_share_hospital_access_and_grant_vehicle_shop() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = flat_skirmish_sim(&compiled, 2);
    let hospital = spawn_template(&mut sim, s, "CAHOSP", PLAYER, 2, 2);
    let tech_hospital = spawn_template(&mut sim, s, "CATHOSP", PLAYER, 10, 2);
    let machine = spawn_template(&mut sim, s, "CAMACH", PLAYER, 4, 10);
    sim.step(&[]).unwrap();
    let eligible = |sim: &engine_sim::Sim, name: &str| {
        let symbol = s
            .iter()
            .find(|entry| entry.kind == engine_schema::RuleKind::Condition && entry.name == name)
            .unwrap();
        sim.observe_house_condition(PLAYER, engine_schema::ConditionId(symbol.id), &mut 100)
            .unwrap()
    };
    assert!(eligible(&sim, "Support_InfantryTechAccess"));
    assert!(eligible(&sim, "Support_MachineTechAccess"));
    sim.step(&[request(s, hospital, "Structure_Sell")]).unwrap();
    sim.step(&[]).unwrap();
    assert!(
        eligible(&sim, "Support_InfantryTechAccess"),
        "second hospital keeps access"
    );
    sim.step(&[request(s, tech_hospital, "Structure_Sell")])
        .unwrap();
    sim.step(&[]).unwrap();
    assert!(
        !eligible(&sim, "Support_InfantryTechAccess"),
        "last hospital revokes access"
    );
    assert!(eligible(&sim, "Support_MachineTechAccess"));
    sim.step(&[request(s, machine, "Structure_Sell")]).unwrap();
    sim.step(&[]).unwrap();
    assert!(!eligible(&sim, "Support_MachineTechAccess"));

    let supply = s.counter("Power_Supply").unwrap();
    let before = sim.counter(ScopeTarget::House(PLAYER), supply).unwrap();
    let power = spawn_template(&mut sim, s, "CAPOWR", PLAYER, 14, 10);
    sim.step(&[]).unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::House(PLAYER), supply),
        Some(before + 200)
    );
    sim.step(&[request(s, power, "Structure_Sell")]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::House(PLAYER), supply),
        Some(before)
    );
}
