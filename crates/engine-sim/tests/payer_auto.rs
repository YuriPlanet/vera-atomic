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
fn auto_queue_uses_the_original_house_or_entity_account_in_each_cost_mode() {
    for scope in ["House", "Entity"] {
        for mode in ["Prepay", "DuringCharge", "PayOnCast"] {
            let mount = if scope == "Entity" {
                "Counters=Money\n"
            } else {
                ""
            };
            let ini = format!(
                "[Counter:Money]\nScope={scope}\nMin=0\nMax=100\nInitial=50\n\
[Counter:Done]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Factory]\nAbilities=Build\n{mount}\
[Entity:Unit]\nEvents=Produced\n\
[Event:Produced]\nEvent=OnProducedFromFactory\nEffect=Eff_AddCounter(CasterHouse,Done,1)\n\
[QueueManager:Q]\nScope=House\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
[Ability:Build]\nTriggerMode=Auto\nStartCondition=Cond_CounterLT(OwnerHouse,Done,1)\nQueueManager=Q\nChargeTime=4\nCostMode={mode}\nCost=Money(30)\nProduceEntity=Unit\n"
            );
            let compiled = compile_ini("auto-payer.ini", &ini).unwrap();
            let factory = compiled.symbols.template("Factory").unwrap();
            let unit = compiled.symbols.template("Unit").unwrap();
            let money = compiled.symbols.counter("Money").unwrap();
            let done = compiled.symbols.counter("Done").unwrap();
            let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map()).unwrap();
            sim.step(&[Command::Spawn {
                template: factory,
                house: HouseId(0),
                position: position(1, 1),
            }])
            .unwrap();
            let actor = sim.entities().next().unwrap();
            let account = if scope == "House" {
                ScopeTarget::House(HouseId(0))
            } else {
                ScopeTarget::Entity(actor)
            };
            for _ in 0..15 {
                if sim.counter(ScopeTarget::House(HouseId(0)), done) == Some(1) {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), done),
                Some(1),
                "{scope} {mode}"
            );
            assert_eq!(sim.counter(account, money), Some(20), "{scope} {mode}");
            assert_eq!(
                sim.entities()
                    .filter(|&id| sim.template(id) == Some(unit))
                    .count(),
                1
            );
            for _ in 0..3 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(
                sim.counter(account, money),
                Some(20),
                "{scope} {mode}: no duplicate"
            );
        }
    }
}
