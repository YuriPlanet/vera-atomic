// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn skirmish_pack_range_sites_placement_power_and_visibility() {
    let (c, _) = compile_skirmish_pack();
    let s = &c.symbols;
    let mut sim = flat_skirmish_sim(&c, 2);
    let house = ScopeTarget::House(PLAYER);
    let demand = s.counter("Power_Demand").unwrap();
    let rival = HouseId(1);
    spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    let lab = place_building(&mut sim, s, "GATECH", PLAYER, 15, 10);
    assert_eq!(sim.health(lab), Some((500, 500)));
    let plant = place_building(&mut sim, s, "GAPOWR", PLAYER, 10, 15);
    let point = CellCoord { x: 19, y: 18 };
    let scout = spawn_template(&mut sim, s, "E2", rival, point.x, point.y);
    let gap = place_building(&mut sim, s, "GAGAP", PLAYER, 15, 14);
    assert_eq!(sim.is_blueprint_pending(gap), Some(false));
    assert_eq!(sim.counter(house, demand), Some(200));
    assert!(!sim.has_tag(
        ScopeTarget::Entity(gap),
        s.tag("Economy_Capturable").unwrap()
    ));
    assert_eq!(sim.fog_at(rival, point), Some(engine_sim::FogCell::Visible));
    sim.step(&[Command::Despawn { entity: scout }]).unwrap();
    for _ in 0..121 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.fog_at(rival, point),
        Some(engine_sim::FogCell::Unexplored)
    );
    sim.step(&[mechanics::request(s, plant, "Structure_Sell")])
        .unwrap();
    assert_eq!(
        sim.counter(house, s.counter("Power_Supply").unwrap()),
        Some(0)
    );
    let scout = spawn_template(&mut sim, s, "E2", rival, point.x, point.y);
    assert_eq!(sim.fog_at(rival, point), Some(engine_sim::FogCell::Visible));
    sim.step(&[Command::Despawn { entity: scout }]).unwrap();
    for _ in 0..121 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.fog_at(rival, point), Some(engine_sim::FogCell::Visible));
    for (name, power) in [("NAPSIS_OnMap", 50), ("NAPSYB", 100)] {
        let id = spawn_template(&mut sim, s, name, PLAYER, 25, 25);
        assert_ne!(sim.is_blueprint_pending(id), Some(true));
        assert_eq!(sim.counter(house, demand), Some(200 + power));
        assert_eq!(
            sim.has_tag(ScopeTarget::Entity(id), s.tag("Match_RadarReady").unwrap()),
            name == "NAPSIS_OnMap"
        );
        sim.step(&[mechanics::request(s, id, "Structure_Sell")])
            .unwrap();
        assert_eq!(sim.counter(house, demand), Some(200));
    }
}

#[test]
fn skirmish_pack_observed_mixed_delivery_matches_unobserved_frames() {
    let (c, _) = compile_skirmish_pack();
    let s = &c.symbols;
    let run = |enabled| {
        let mut sim = flat_skirmish_sim(&c, 2);
        sim.set_presentation_enabled(enabled);
        spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
        place_building(&mut sim, s, "GAREFN", PLAYER, 15, 10);
        for _ in 0..20 {
            sim.step(&[]).unwrap();
        }
        let miner = sim
            .entities()
            .find(|&id| sim.template(id) == s.template("CMIN"))
            .unwrap();
        let add = |counter: &str, delta| Command::AddCounter {
            target: ScopeTarget::Entity(miner),
            counter: s.counter(counter).unwrap(),
            delta,
        };
        sim.step(&[add("Counter_ChronoOre", 14), add("Counter_ChronoGem", 6)])
            .unwrap();
        let mut hashes = Vec::new();
        let mut receipts = Vec::new();
        for _ in 0..150 {
            sim.step(&[]).unwrap();
            hashes.push(sim.state_hash());
            receipts.extend(
                sim.counter_receipts()
                    .iter()
                    .filter(|r| {
                        r.source == miner
                            && r.house == PLAYER
                            && Some(r.counter) == s.counter("Economy_Credits")
                    })
                    .map(|r| r.delta),
            );
        }
        assert_eq!(receipts, if enabled { vec![650] } else { vec![] });
        hashes
    };
    assert_eq!(run(true), run(false));
}

#[test]
fn skirmish_pack_oil_receipt_excludes_capture_and_records_only_actual_credit() {
    let (c, _) = compile_skirmish_pack();
    let s = &c.symbols;
    let mut sim = flat_skirmish_sim(&c, 3);
    sim.set_presentation_enabled(true);
    spawn_template(&mut sim, s, "GACNST", PLAYER, 15, 12);
    spawn_template(&mut sim, s, "NACNST", HouseId(1), 25, 22);
    sim.step(&[Command::Spawn {
        template: s.template("Terrain_NeutralMarker").unwrap(),
        house: HouseId(2),
        position: cell_pos(2, 2),
    }])
    .unwrap();
    let engineer = spawn_template(&mut sim, s, "ENGINEER", PLAYER, 4, 4);
    let well = spawn_template(&mut sim, s, "CAOILD", HouseId(2), 8, 4);
    sim.step(&[mechanics::request(s, engineer, "Engineer_Capture")])
        .unwrap();
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: engineer.into(),
        cast: sim.cast_sessions(engineer)[0].id,
        target: AbilityTarget::Entity(well),
    }])
    .unwrap();
    let wallet = s.counter("Economy_Credits").unwrap();
    let owner = ScopeTarget::House(PLAYER);
    for _ in 0..160 {
        if sim.owner(well) == Some(PLAYER) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.owner(well), Some(PLAYER));
    let balance = sim.counter(owner, wallet).unwrap();
    assert_eq!(balance, 1000);
    sim.step(&[Command::AddCounter {
        counter: wallet,
        target: owner,
        delta: 999993 - balance,
    }])
    .unwrap();
    let mut amounts = Vec::new();
    for _ in 0..205 {
        sim.step(&[]).unwrap();
        amounts.extend(
            sim.counter_receipts()
                .iter()
                .filter(|r| r.source == well && r.counter == wallet && r.house == PLAYER)
                .map(|r| r.delta),
        );
    }
    assert_eq!(amounts, [7]);
    assert_eq!(sim.counter(owner, wallet), Some(1000000));
}
