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
fn direct_affordability_projects_prepaid_account_and_minimum_without_mutation() {
    for scope in ["House", "Entity"] {
        for mode in ["Prepay", "DuringCharge", "PayOnCast"] {
            let mount = if scope == "Entity" {
                "Counters=Money\n"
            } else {
                ""
            };
            let ini = format!(
                "[Counter:Money]\nScope={scope}\nMin=20\nMax=100\nInitial=45\n\
[Counter:Done]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Actor]\nAbilities=Act\n{mount}\
[Ability:Act]\nTriggerMode=Active\nChargeTime=4\nCostMode={mode}\nCost=Money(30)\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n"
            );
            let compiled = compile_ini("affordability-view.ini", &ini).unwrap();
            let actor_type = compiled.symbols.template("Actor").unwrap();
            let ability = compiled.symbols.ability("Act").unwrap();
            let money = compiled.symbols.counter("Money").unwrap();
            let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map()).unwrap();
            sim.step(&[Command::Spawn {
                template: actor_type,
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
            let hash = sim.state_hash();
            let view = sim.observe_ability(HouseId(0), actor, ability).unwrap();
            assert_eq!(view.upfront_affordable, mode != "Prepay", "{scope} {mode}");
            assert_eq!(sim.state_hash(), hash, "observation changes no state");
            sim.step(&[Command::AddCounter {
                target: account,
                counter: money,
                delta: 5,
            }])
            .unwrap();
            assert!(
                sim.observe_ability(HouseId(0), actor, ability)
                    .unwrap()
                    .upfront_affordable,
                "{scope} {mode}"
            );
        }
    }
}
