// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! I34 reward production chain: real queue admission, charge, exit or blueprint
//! placement (never direct product Spawn), cross-factory mounts, Can_Build
//! boundaries (BuildLimit, funds, factory category), and AbandonWhen refunds.

use super::*;
use engine_sim::ProductionDiagnosticKind;
use std::collections::BTreeMap;

struct RewardSpec {
    reward: &'static str,
    ability: &'static str,
    product: &'static str,
    factories: [&'static str; 3],
    cross: usize,
}

const SPECS: [RewardSpec; 8] = [
    RewardSpec {
        reward: "SNIPE",
        ability: "SNIPE_Train",
        product: "SNIPE",
        factories: ["GAPILE", "NAHAND", "YABRCK"],
        cross: 2,
    },
    RewardSpec {
        reward: "TERROR",
        ability: "TERROR_Train",
        product: "TERROR",
        factories: ["GAPILE", "NAHAND", "YABRCK"],
        cross: 0,
    },
    RewardSpec {
        reward: "DESO",
        ability: "DESO_Train",
        product: "DESO",
        factories: ["GAPILE", "NAHAND", "YABRCK"],
        cross: 0,
    },
    RewardSpec {
        reward: "YURI",
        ability: "YURI_Train",
        product: "YURI",
        factories: ["GAPILE", "NAHAND", "YABRCK"],
        cross: 1,
    },
    RewardSpec {
        reward: "TNKD",
        ability: "TNKD_Train",
        product: "TNKD",
        factories: ["GAWEAP", "NAWEAP", "YAWEAP"],
        cross: 2,
    },
    RewardSpec {
        reward: "TTNK",
        ability: "TTNK_Train",
        product: "TTNK",
        factories: ["GAWEAP", "NAWEAP", "YAWEAP"],
        cross: 0,
    },
    RewardSpec {
        reward: "DTRUCK",
        ability: "DTRUCK_Train",
        product: "DTRUCK",
        factories: ["GAWEAP", "NAWEAP", "YAWEAP"],
        cross: 2,
    },
    RewardSpec {
        reward: "GTGCAN",
        ability: "GTGCAN_Build",
        product: "GTGCAN",
        factories: ["GACNST", "NACNST", "YACNST"],
        cross: 2,
    },
];

fn admitted(
    sim: &Sim,
    house: HouseId,
    factory: EntityId,
    ability: engine_schema::AbilityId,
) -> bool {
    sim.observe_production_admission(house, factory, ability, &mut 16_384)
        .expect("admission observation must succeed within budget")
}

fn denial(
    sim: &Sim,
    house: HouseId,
    factory: EntityId,
    ability: engine_schema::AbilityId,
) -> Option<ProductionDiagnosticKind> {
    sim.observe_production_denial(house, factory, ability, &mut 16_384)
        .expect("denial observation must succeed within budget")
}

/// Spawn a blueprint on a clear staging cell, then place it via the real
/// Ability_PlaceBuilding cast on a reachable cell near existing Match_BaseNormal conyards.
pub(super) fn place_blueprint_near_base(
    sim: &mut Sim,
    s: &engine_schema::Symbols,
    name: &str,
    keep: bool,
) -> EntityId {
    let t = s.template(name).unwrap();
    let place = s.ability("Ability_PlaceBuilding").unwrap();
    let mut candidates = Vec::new();
    for y in (4..50).step_by(4) {
        for x in (4..52).step_by(4) {
            candidates.push((x, y));
        }
    }
    for (x, y) in candidates {
        let id = spawn_template(sim, s, name, PLAYER, 60, 60);
        sim.step(&[request_id(PLAYER, id, place)]).unwrap();
        let cast = sim.cast_sessions(id).first().map(|v| v.id);
        let Some(cast) = cast else {
            sim.step(&[Command::Despawn { entity: id }]).unwrap();
            continue;
        };
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: PLAYER,
            caster: id.into(),
            cast,
            target: AbilityTarget::Cell(CellCoord { x, y }),
        }])
        .unwrap();
        if sim.is_blueprint_pending(id) == Some(false) {
            for _ in 0..20 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(sim.template(id), Some(t), "{name} placed without transform");
            if keep {
                return id;
            }
            sim.step(&[Command::Despawn { entity: id }]).unwrap();
            return id;
        }
        sim.step(&[Command::Despawn { entity: id }]).unwrap();
    }
    panic!("{name} could not find a valid base placement cell");
}

fn place_conyard(
    sim: &mut Sim,
    s: &engine_schema::Symbols,
    name: &str,
    x: i32,
    y: i32,
) -> EntityId {
    let id = spawn_template(sim, s, name, PLAYER, x, y);
    assert_eq!(
        sim.is_blueprint_pending(id),
        Some(false),
        "{name} non-blueprint"
    );
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(id),
            s.counter("Structure_Placed").unwrap()
        ),
        Some(1)
    );
    id
}

fn place_yard_and_power(sim: &mut Sim, s: &engine_schema::Symbols) {
    place_conyard(sim, s, "GACNST", 10, 10);
    place_blueprint_near_base(sim, s, "GAPOWR", true);
    place_blueprint_near_base(sim, s, "GAPOWR", true);
}

/// Enqueue through the ordinary RequestAbility path and wait for a NEW product
/// entity from the queue. Never spawns the product directly.
fn produce_from_queue(
    sim: &mut Sim,
    s: &engine_schema::Symbols,
    factory: EntityId,
    ability: &str,
    product: &str,
) -> EntityId {
    let before: BTreeSet<EntityId> = sim.entities().collect();
    let ab = s.ability(ability).unwrap();
    let cash_before = cash(sim, s, PLAYER);
    sim.step(&[request_id(PLAYER, factory, ab)]).unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    let prod_t = s.template(product).unwrap();
    for _ in 0..6000 {
        sim.step(&[]).unwrap();
        if let Some(found) = sim
            .entities()
            .find(|e| !before.contains(e) && sim.template(*e) == Some(prod_t))
        {
            assert!(
                cash(sim, s, PLAYER) < cash_before,
                "{ability} charged Economy_Credits"
            );
            assert_eq!(sim.owner(found), Some(PLAYER));
            return found;
        }
    }
    panic!(
        "{ability} failed to deliver {product}: denial={:?} poweroff={} money={}",
        denial(sim, PLAYER, factory, ab),
        sim.has_tag(ScopeTarget::Entity(factory), s.tag("Power_Off").unwrap()),
        cash(sim, s, PLAYER),
    );
}

fn probe_place_coords(sim: &mut Sim, s: &engine_schema::Symbols, name: &str) -> (i32, i32) {
    let place = s.ability("Ability_PlaceBuilding").unwrap();
    for y in (4..52).step_by(2) {
        for x in (4..54).step_by(2) {
            let probe = spawn_template(sim, s, name, PLAYER, 60, 60);
            sim.step(&[request_id(PLAYER, probe, place)]).unwrap();
            let cast = sim.cast_sessions(probe).first().map(|v| v.id);
            if let Some(cast) = cast {
                sim.step(&[Command::SelectAbilityTarget {
                    stage: 0,
                    attempt: 0,
                    house: PLAYER,
                    caster: probe.into(),
                    cast,
                    target: AbilityTarget::Cell(CellCoord { x, y }),
                }])
                .unwrap();
                if sim.is_blueprint_pending(probe) == Some(false) {
                    let cell = sim.position(probe).unwrap().cell_floor();
                    sim.step(&[Command::Despawn { entity: probe }]).unwrap();
                    for _ in 0..4 {
                        sim.step(&[]).unwrap();
                    }
                    return (cell.x, cell.y);
                }
            }
            sim.step(&[Command::Despawn { entity: probe }]).unwrap();
        }
    }
    panic!("no probe cell found for {name}");
}

fn place_real_gtgcan(sim: &mut Sim, s: &engine_schema::Symbols, blueprint: EntityId) {
    let (x, y) = probe_place_coords(sim, s, "GTGCAN");
    let place = s.ability("Ability_PlaceBuilding").unwrap();
    sim.step(&[request_id(PLAYER, blueprint, place)]).unwrap();
    let cast = sim
        .cast_sessions(blueprint)
        .first()
        .map(|v| v.id)
        .expect("place cast");
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: blueprint.into(),
        cast,
        target: AbilityTarget::Cell(CellCoord { x, y }),
    }])
    .unwrap();
    assert_eq!(
        sim.is_blueprint_pending(blueprint),
        Some(false),
        "real produced GTGCAN placed at verified free cell ({x},{y})"
    );
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(blueprint),
            s.counter("Structure_Placed").unwrap()
        ),
        Some(1)
    );
}

#[test]
fn secret_lab_eight_rewards_real_cross_factory_production_and_building_placement() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    // Side 0 (American), Technology_RoomTechLevel=1, no radar and no NAPSIS: normal qualification
    // fails for every one of the eight rewards before any lab exists.
    let mut sim = wide_sim(&compiled, &[0, 5]);
    place_yard_and_power(&mut sim, s);
    place_conyard(&mut sim, s, "NACNST", 28, 10);
    place_conyard(&mut sim, s, "YACNST", 44, 10);

    let mut by_name = BTreeMap::new();
    for name in ["GAPILE", "NAHAND", "YABRCK", "GAWEAP", "NAWEAP", "YAWEAP"] {
        by_name.insert(name, place_blueprint_near_base(&mut sim, s, name, true));
    }
    for e in sim.entities().collect::<Vec<_>>() {
        if let Some(t) = sim.template(e) {
            for name in ["GACNST", "NACNST", "YACNST"] {
                if t == s.template(name).unwrap() {
                    by_name.entry(name).or_insert(e);
                }
            }
        }
    }
    fund(&mut sim, s, PLAYER, 1_000_000);
    lower_room_tech(&mut sim, s, -9);

    for spec in &SPECS {
        let ab = s.ability(spec.ability).unwrap();
        for fac_name in spec.factories {
            let fac = by_name[fac_name];
            assert!(
                !admitted(&sim, PLAYER, fac, ab),
                "{} normal access must fail without lab on {fac_name}: {:?}",
                spec.ability,
                denial(&sim, PLAYER, fac, ab)
            );
        }
    }

    // Draw pool CASLABs until the owner holds all 8 reward tags simultaneously.
    let mut seen = BTreeSet::new();
    for i in 0..120 {
        let (x, y) = (2 + (i % 12) * 5, 48 + (i / 12) * 4);
        if y > 56 {
            break;
        }
        let lab = spawn_template(&mut sim, s, "CASLAB", PLAYER, x, y);
        let r = entity_reward(&sim, s, lab).unwrap();
        seen.insert(r);
        if seen.len() == 8 {
            break;
        }
    }
    assert_eq!(
        seen.len(),
        8,
        "owner obtained all 8 distinct reward sources"
    );

    // With lab grants: every reward is admitted on ALL THREE category factories,
    // even with Technology_RoomTechLevel=1, wrong nation and no radar/sensor.
    for spec in &SPECS {
        let ab = s.ability(spec.ability).unwrap();
        assert!(
            compiled.rules.abilities[ab.0 as usize]
                .abandon_when
                .is_some(),
            "{} has pure-INI AbandonWhen policy",
            spec.ability
        );
        for fac_name in spec.factories {
            let fac = by_name[fac_name];
            assert!(
                admitted(&sim, PLAYER, fac, ab),
                "{} lab access must admit on cross-mounted {fac_name}: {:?}",
                spec.ability,
                denial(&sim, PLAYER, fac, ab)
            );
        }
    }

    // Factory category / template mounting is NOT bypassed by the lab grant.
    assert_eq!(
        denial(
            &sim,
            PLAYER,
            by_name["GAWEAP"],
            s.ability("SNIPE_Train").unwrap()
        ),
        Some(ProductionDiagnosticKind::AbilityNotMounted)
    );
    assert_eq!(
        denial(
            &sim,
            PLAYER,
            by_name["GAPILE"],
            s.ability("TNKD_Train").unwrap()
        ),
        Some(ProductionDiagnosticKind::AbilityNotMounted)
    );
    assert_eq!(
        denial(
            &sim,
            PLAYER,
            by_name["GAPILE"],
            s.ability("GTGCAN_Build").unwrap()
        ),
        Some(ProductionDiagnosticKind::AbilityNotMounted)
    );

    // Unsellable: CASLAB never mounts Structure_Sell (retail Unsellable=yes).
    let caslab_t = s.template("CASLAB").unwrap();
    let sell = s.ability("Structure_Sell").unwrap();
    assert!(
        !compiled.rules.templates()[caslab_t.0 as usize]
            .abilities
            .contains(&sell),
        "CASLAB must not mount Structure_Sell"
    );
    assert!(!house_labs(&sim, s, PLAYER).is_empty());

    // Real queue production for all 8 rewards from non-native cross-mounted factories.
    let mut cross_produced = 0;
    for spec in &SPECS {
        let fac = by_name[spec.factories[spec.cross]];
        let out = produce_from_queue(&mut sim, s, fac, spec.ability, spec.product);
        if spec.reward == "GTGCAN" {
            assert_eq!(
                sim.is_blueprint_pending(out),
                Some(true),
                "GTGCAN blueprint first"
            );
            place_real_gtgcan(&mut sim, s, out);
            assert_eq!(sim.owner(out), Some(PLAYER));
            cross_produced += 1;
        } else {
            assert_ne!(sim.is_blueprint_pending(out), Some(true));
            cross_produced += 1;
        }
    }
    assert_eq!(
        cross_produced, 8,
        "all 8 rewards delivered by real production"
    );
}

#[test]
fn secret_lab_normal_country_radar_and_tech_paths_remain_intact_without_lab() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    // British (side 4) with power and GAPILE but no radar: SNIPE denied until radar ready.
    let mut british = wide_sim(&compiled, &[4, 5]);
    place_yard_and_power(&mut british, s);
    let barracks = place_blueprint_near_base(&mut british, s, "GAPILE", true);
    fund(&mut british, s, PLAYER, 500_000);
    let snipe = s.ability("SNIPE_Train").unwrap();
    assert!(!admitted(&british, PLAYER, barracks, snipe));

    let radar = place_blueprint_near_base(&mut british, s, "AMRADR", true);
    let radar_tag = s.tag("Match_RadarReady").unwrap();
    for _ in 0..300 {
        british.step(&[]).unwrap();
        if admitted(&british, PLAYER, barracks, snipe) {
            break;
        }
    }
    assert!(
        british.has_tag(ScopeTarget::Entity(radar), radar_tag),
        "AMRADR reached Match_RadarReady tag"
    );
    assert!(
        admitted(&british, PLAYER, barracks, snipe),
        "British normal radar+country access still admits SNIPE without a lab: {:?}",
        denial(&british, PLAYER, barracks, snipe)
    );
    assert_eq!(house_reward_count(&british, s, PLAYER, "SNIPE"), 0);

    // French (side 2) normal GTGCAN path via radar + conyard remains intact.
    let mut french = wide_sim(&compiled, &[2, 5]);
    place_yard_and_power(&mut french, s);
    place_blueprint_near_base(&mut french, s, "AMRADR", true);
    fund(&mut french, s, PLAYER, 500_000);
    let gtg = s.ability("GTGCAN_Build").unwrap();
    let yard = french
        .entities()
        .find(|&e| french.template(e) == s.template("GACNST"))
        .unwrap();
    for _ in 0..300 {
        french.step(&[]).unwrap();
        if admitted(&french, PLAYER, yard, gtg) {
            break;
        }
    }
    assert!(
        admitted(&french, PLAYER, yard, gtg),
        "French radar normal GTGCAN intact: {:?}",
        denial(&french, PLAYER, yard, gtg)
    );
    assert_eq!(house_reward_count(&french, s, PLAYER, "GTGCAN"), 0);
}

#[test]
fn secret_lab_production_limit_and_insufficient_funds_still_apply() {
    let extra = format!(
        "[Entity:SNIPE]\nProductionLimit=1\n{}",
        fixed_lab_extra("SNIPE_LabReward")
    );
    let compiled = compile_extra(&[("limit-lab.ini", extra.as_str())]);
    let s = &compiled.symbols;
    let mut sim = wide_sim(&compiled, &[0, 5]);
    place_yard_and_power(&mut sim, s);
    let barracks = place_blueprint_near_base(&mut sim, s, "GAPILE", true);
    fund(&mut sim, s, PLAYER, 500_000);
    let lab = spawn_template(&mut sim, s, "CASLAB", PLAYER, 44, 40);
    assert_eq!(entity_reward(&sim, s, lab), Some("SNIPE"));
    let ab = s.ability("SNIPE_Train").unwrap();
    assert!(admitted(&sim, PLAYER, barracks, ab));

    let first = produce_from_queue(&mut sim, s, barracks, "SNIPE_Train", "SNIPE");
    assert_eq!(sim.owner(first), Some(PLAYER));
    assert_eq!(house_reward_count(&sim, s, PLAYER, "SNIPE"), 1);
    assert!(!admitted(&sim, PLAYER, barracks, ab));
    assert_eq!(
        denial(&sim, PLAYER, barracks, ab),
        Some(ProductionDiagnosticKind::ProductLimit),
        "ProductLimit still enforced after lab bypasses Can_Build gates"
    );

    // Insufficient funds on an explicit Prepay queue ability gated by lab grant.
    let extra_cash = format!(
        "[Ability:LabCashProbe]\nTriggerMode=Active\nQueueManager=QueueManager_InfantryQueue\nProduceEntity=SNIPE\nChargeTime=300\nCost=Economy_Credits(1000)\nCostMode=Prepay\nTechnologyGate.Requires=Match_HasLabSNIPE\nStartCondition=Structure_BuildingPlaced\n[Entity:GAPILE]\nAbilities=CCOMAND_Train,CIVAN_Train,PTROOP_Train,SPY_Train,E1_Train,CLEG_Train,ENGINEER_Train,SENGINEER_Train,YENGINEER_Train,ADOG_Train,GGI_Train,JUMPJET_Train,GHOST_Train,SNIPE_Train,TANY_Train,YADOG_Train,TERROR_Train,DESO_Train,YURI_Train,LabCashProbe\n{}",
        fixed_lab_extra("SNIPE_LabReward")
    );
    let compiled2 = compile_extra(&[("cash-lab.ini", extra_cash.as_str())]);
    let s2 = &compiled2.symbols;
    let mut sim2 = wide_sim(&compiled2, &[0, 5]);
    place_yard_and_power(&mut sim2, s2);
    let bar2 = place_blueprint_near_base(&mut sim2, s2, "GAPILE", true);
    fund(&mut sim2, s2, PLAYER, 500_000);
    spawn_template(&mut sim2, s2, "CASLAB", PLAYER, 44, 40);
    let probe_ab = s2.ability("LabCashProbe").unwrap();
    assert!(admitted(&sim2, PLAYER, bar2, probe_ab));
    let have = cash(&sim2, s2, PLAYER);
    sim2.step(&[Command::AddCounter {
        target: ScopeTarget::House(PLAYER),
        counter: s2.counter("Economy_Credits").unwrap(),
        delta: -have,
    }])
    .unwrap();
    assert_eq!(cash(&sim2, s2, PLAYER), 0);
    assert_eq!(
        denial(&sim2, PLAYER, bar2, probe_ab),
        Some(ProductionDiagnosticKind::InsufficientFunds),
        "Money=0 must deny Prepay lab-authorized order"
    );
    sim2.step(&[request_id(PLAYER, bar2, probe_ab)]).unwrap();
    let q = compiled2.rules.abilities[probe_ab.0 as usize]
        .queue_manager
        .unwrap();
    assert!(
        sim2.house_production_queue(PLAYER, q)
            .iter()
            .all(|o| o.ability != probe_ab),
        "unfunded lab-authorized order is rejected, never free-spawned"
    );
}

#[test]
fn secret_lab_abandon_when_refunds_queue_and_charge_stages_once_and_keeps_products() {
    let extra = fixed_lab_extra("SNIPE_LabReward");
    let compiled = compile_extra(&[
        ("abandon-lab.ini", extra.as_str()),
        (
            "factory-switches.ini",
            super::super::switch::FACTORY_SWITCHES,
        ),
    ]);
    let s = &compiled.symbols;
    let mut sim = wide_sim(&compiled, &[0, 5]);
    place_yard_and_power(&mut sim, s);
    let barracks = place_blueprint_near_base(&mut sim, s, "GAPILE", true);
    fund(&mut sim, s, PLAYER, 500_000);
    let lab = spawn_template(&mut sim, s, "CASLAB", PLAYER, 44, 40);
    assert_eq!(entity_reward(&sim, s, lab), Some("SNIPE"));
    let ab = s.ability("SNIPE_Train").unwrap();

    // 1. Completed and exited product before loss must survive later revocation.
    let completed = produce_from_queue(&mut sim, s, barracks, "SNIPE_Train", "SNIPE");
    assert_eq!(sim.owner(completed), Some(PLAYER));
    let after_first_cash = cash(&sim, s, PLAYER);

    // 2. Enqueue two new orders: one charging, one queued/partially charging.
    sim.step(&[request_id(PLAYER, barracks, ab)]).unwrap();
    sim.step(&[request_id(PLAYER, barracks, ab)]).unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    let q = compiled.rules.abilities[ab.0 as usize]
        .queue_manager
        .unwrap();
    assert_eq!(
        sim.house_production_queue(PLAYER, q)
            .iter()
            .filter(|o| o.ability == ab)
            .count(),
        2
    );
    assert!(
        cash(&sim, s, PLAYER) < after_first_cash,
        "charge debited Economy_Credits"
    );

    // Match_NotTrainSNIPE only checks admission. A lab grant keeps the queue active
    // when the factory loses power.
    sim.step(&[request_id(
        PLAYER,
        barracks,
        s.ability("Structure_TogglePower").unwrap(),
    )])
    .unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(barracks), s.tag("Power_Off").unwrap()));
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.house_production_queue(PLAYER, q)
            .iter()
            .filter(|o| o.ability == ab)
            .count(),
        2,
        "factory-only power toggle must not trigger lab AbandonWhen"
    );
    sim.step(&[request_id(
        PLAYER,
        barracks,
        s.ability("Structure_TogglePower").unwrap(),
    )])
    .unwrap();

    // 3. Lose the lab source: both in-progress and queued orders are abandoned and
    // every paid installment is refunded exactly once, while completed product stays.
    sim.step(&[Command::Despawn { entity: lab }]).unwrap();
    assert!(
        sim.house_production_queue(PLAYER, q)
            .iter()
            .all(|o| o.ability != ab),
        "loss of lab admission abandons both active and queued orders immediately"
    );
    assert_eq!(
        cash(&sim, s, PLAYER),
        after_first_cash,
        "AbandonWhen refund restores all paid Economy_Credits exactly once"
    );
    for _ in 0..30 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        cash(&sim, s, PLAYER),
        after_first_cash,
        "no repeated refund"
    );
    assert!(sim.entities().any(|e| e == completed));
    assert_eq!(sim.owner(completed), Some(PLAYER));
    assert!(!admitted(&sim, PLAYER, barracks, ab));

    // 4. Rebuilding a fresh lab source re-authorizes and trains cleanly.
    let new_lab = spawn_template(&mut sim, s, "CASLAB", PLAYER, 49, 40);
    assert_eq!(entity_reward(&sim, s, new_lab), Some("SNIPE"));
    assert!(admitted(&sim, PLAYER, barracks, ab));
    let second = produce_from_queue(&mut sim, s, barracks, "SNIPE_Train", "SNIPE");
    assert_ne!(second, completed);
    assert!(sim.entities().any(|e| e == completed));
}
