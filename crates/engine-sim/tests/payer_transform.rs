// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Account scope and fee modes exercised through authored INI and public commands.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn position(x: i64, y: i64) -> Position {
    let axis = |value| SimFixed::from_bits((value << 32) + (1_i64 << 31));
    Position {
        x: axis(x),
        y: axis(y),
    }
}

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}

fn houses() -> Vec<HouseSetup> {
    (0..2)
        .map(|side| HouseSetup {
            side,
            alliance: side,
        })
        .collect()
}

#[test]
fn self_transform_newborn_can_spend_its_own_wallet_from_on_spawn() {
    for mode in ["Prepay", "PayOnCast"] {
        let ini = "\
[Counter:Wallet]\nScope=Entity\nMin=0\nMax=100\nInitial=100\n\
[Entity:OldFactory]\nCounters=Wallet\nAbilities=Morph\n\
[Entity:NewFactory]\nCounters=Wallet\nAbilities=Train\nEvents=AutoQueue\n\
[Entity:Soldier]\n\
[QueueManager:Queue]\nScope=House\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
[Ability:Morph]\nTriggerMode=Active\nChargeTime=1\nCostMode=Prepay\nCost=Wallet(30)\nEffects=Eff_TransformEntity(Self,NewFactory)\n\
[Ability:Train]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=5\nCostMode=Prepay\nCost=Wallet(20)\nProduceEntity=Soldier\n\
[Event:AutoQueue]\nEvent=OnSpawn\nEffect=Eff_EnqueueAbility(Self,Train)\n";
        let ini = ini.replace(
            "ChargeTime=1\nCostMode=Prepay",
            &format!("ChargeTime=1\nCostMode={mode}"),
        );
        let compiled = compile_ini("transform-entity-payer.ini", &ini).unwrap();
        let old_type = compiled.symbols.template("OldFactory").unwrap();
        let new_type = compiled.symbols.template("NewFactory").unwrap();
        let soldier = compiled.symbols.template("Soldier").unwrap();
        let morph = compiled.symbols.ability("Morph").unwrap();
        let train = compiled.symbols.ability("Train").unwrap();
        let manager = compiled.rules.abilities[train.0 as usize]
            .queue_manager
            .unwrap();
        let wallet = compiled.symbols.counter("Wallet").unwrap();
        let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map()).unwrap();
        sim.step(&[Command::Spawn {
            template: old_type,
            house: HouseId(0),
            position: position(1, 1),
        }])
        .unwrap();
        let old = sim.entities().next().unwrap();
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: old,
            ability: morph,
        }])
        .unwrap();
        for _ in 0..4 {
            if !sim.is_alive(old) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert!(!sim.is_alive(old));
        let new = sim
            .entities()
            .find(|&id| sim.template(id) == Some(new_type))
            .expect("transformed factory");
        assert_ne!(old, new);
        assert_eq!(sim.counter(ScopeTarget::Entity(new), wallet), Some(80));
        let orders = sim.house_production_queue(HouseId(0), manager);
        assert_eq!(orders.len(), 1);
        assert_eq!(orders[0].payer, Some(ScopeTarget::Entity(new)));
        for _ in 0..12 {
            if sim.entities().any(|id| sim.template(id) == Some(soldier)) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.entities()
                .filter(|&id| sim.template(id) == Some(soldier))
                .count(),
            1
        );
        assert!(sim.house_production_queue(HouseId(0), manager).is_empty());
        assert_eq!(sim.counter(ScopeTarget::Entity(new), wallet), Some(80));
    }
}

#[test]
fn ordinary_counter_write_still_conflicts_with_self_transform() {
    let ini = "\
[Counter:Wallet]\nScope=Entity\nMin=0\nMax=100\nInitial=100\n\
[Entity:Old]\nCounters=Wallet\nAbilities=Morph\n\
[Entity:New]\n\
[Ability:Morph]\nTriggerMode=Active\nChargeTime=1\nCostMode=PayOnCast\nCost=Wallet(30)\n\
Effects=Eff_AddCounter(Self,Wallet,-1),Eff_TransformEntity(Self,New)\n";
    let compiled = compile_ini("transform-conflicting-write.ini", ini).unwrap();
    let old_type = compiled.symbols.template("Old").unwrap();
    let new_type = compiled.symbols.template("New").unwrap();
    let ability = compiled.symbols.ability("Morph").unwrap();
    let wallet = compiled.symbols.counter("Wallet").unwrap();
    let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map()).unwrap();
    sim.step(&[Command::Spawn {
        template: old_type,
        house: HouseId(0),
        position: position(1, 1),
    }])
    .unwrap();
    let old = sim.entities().next().unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: old,
        ability,
    }])
    .unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.is_alive(old));
    assert!(!sim.entities().any(|id| sim.template(id) == Some(new_type)));
    assert_eq!(sim.counter(ScopeTarget::Entity(old), wallet), Some(100));
}

#[test]
fn rejected_transform_effect_budget_keeps_entity_payment_unchanged() {
    let counters: String = (0..engine_sim::MAX_DERIVED_EVENTS)
        .map(|i| format!("[Counter:C{i}]\nScope=Global\nMin=0\nMax=1\nInitial=0\n"))
        .collect();
    let effects = (0..engine_sim::MAX_DERIVED_EVENTS)
        .map(|i| format!("Eff_AddCounter(Global,C{i},1)"))
        .collect::<Vec<_>>()
        .join(",");
    let ini = format!(
        "[Counter:Wallet]\nScope=Entity\nMin=0\nMax=100\nInitial=100\n\
[Entity:Old]\nCounters=Wallet\nAbilities=Morph\n\
[Entity:New]\n\
[Ability:Morph]\nTriggerMode=Active\nChargeTime=1\nCostMode=PayOnCast\nCost=Wallet(30)\n\
Effects=Eff_TransformEntity(Self,New),{effects}\n{counters}"
    );
    let compiled = compile_ini("transform-fuse.ini", &ini).unwrap();
    let old_type = compiled.symbols.template("Old").unwrap();
    let new_type = compiled.symbols.template("New").unwrap();
    let ability = compiled.symbols.ability("Morph").unwrap();
    let wallet = compiled.symbols.counter("Wallet").unwrap();
    let first = compiled.symbols.counter("C0").unwrap();
    let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map()).unwrap();
    sim.step(&[Command::Spawn {
        template: old_type,
        house: HouseId(0),
        position: position(1, 1),
    }])
    .unwrap();
    let old = sim.entities().next().unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: old,
        ability,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    assert!(sim.is_alive(old));
    assert!(!sim.entities().any(|id| sim.template(id) == Some(new_type)));
    assert_eq!(sim.counter(ScopeTarget::Entity(old), wallet), Some(100));
    assert_eq!(sim.counter(ScopeTarget::Global, first), Some(0));
    assert!(!sim.diagnostics().is_empty() || !sim.ability_diagnostics().is_empty());
}
