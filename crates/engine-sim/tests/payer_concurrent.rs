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
fn independent_pay_on_cast_sessions_wake_without_clearing_hold() {
    for scope in ["House", "Entity"] {
        let mount = if scope == "Entity" {
            "Counters=Money\n"
        } else {
            ""
        };
        let ini = format!(
            "[Counter:Money]\nScope={scope}\nMin=0\nMax=100\nInitial=0\n\
[Counter:First]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Counter:Second]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Actor]\nAbilities=A,B\n{mount}\
[Ability:A]\nTriggerMode=Active\nChargeTime=1\nCostMode=PayOnCast\nCost=Money(30)\nEffects=Eff_AddCounter(OwnerHouse,First,1)\n\
[Ability:B]\nTriggerMode=Active\nChargeTime=1\nCostMode=PayOnCast\nCost=Money(30)\nEffects=Eff_AddCounter(OwnerHouse,Second,1)\n"
        );
        let compiled = compile_ini("two-held-sessions.ini", &ini).unwrap();
        let actor_type = compiled.symbols.template("Actor").unwrap();
        let a = compiled.symbols.ability("A").unwrap();
        let b = compiled.symbols.ability("B").unwrap();
        let money = compiled.symbols.counter("Money").unwrap();
        let first = compiled.symbols.counter("First").unwrap();
        let second = compiled.symbols.counter("Second").unwrap();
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
        let request = |ability| Command::RequestAbility {
            house: HouseId(0),
            caster: actor,
            ability,
        };
        let (_, first_op) = sim.step_with_ability_receipt(&[request(a)]).unwrap();
        let (_, second_op) = sim.step_with_ability_receipt(&[request(b)]).unwrap();
        let first_op = first_op.expect("first admitted");
        let second_op = second_op.expect("second admitted");
        assert_ne!(first_op, second_op);
        for _ in 0..4 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.cast_sessions(actor).len(), 2);
        assert!(
            sim.observe_ability(HouseId(0), actor, a)
                .unwrap()
                .waiting_for_funds
        );
        assert!(
            sim.observe_ability(HouseId(0), actor, b)
                .unwrap()
                .waiting_for_funds
        );
        sim.step(&[Command::SetProductionHold {
            house: HouseId(0),
            operation: first_op,
            held: true,
        }])
        .unwrap();
        sim.step(&[Command::AddCounter {
            target: account,
            counter: money,
            delta: 60,
        }])
        .unwrap();
        for _ in 0..5 {
            if sim.counter(ScopeTarget::House(HouseId(0)), second) == Some(1) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), first), Some(0));
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), second), Some(1));
        assert_eq!(sim.counter(account, money), Some(30));
        assert!(sim.observe_ability(HouseId(0), actor, a).unwrap().suspended);
        sim.step(&[Command::SetProductionHold {
            house: HouseId(0),
            operation: first_op,
            held: false,
        }])
        .unwrap();
        for _ in 0..5 {
            if sim.counter(ScopeTarget::House(HouseId(0)), first) == Some(1) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), first), Some(1));
        assert_eq!(sim.counter(account, money), Some(0));
        assert!(sim.cast_sessions(actor).is_empty());
    }
}

#[test]
fn queued_cast_snapshot_reports_the_authoritative_paid_amount() {
    for scope in ["House", "Entity"] {
        for mode in ["Prepay", "DuringCharge", "PayOnCast"] {
            let mounted = if scope == "Entity" {
                "Counters=Money\n"
            } else {
                ""
            };
            let ini = format!(
                "[Counter:Money]\nScope={scope}\nMin=0\nMax=100\nInitial=50\n\
[Counter:Done]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Actor]\nAbilities=Act\n{mounted}\
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\n\
[Ability:Act]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=2\nCostMode={mode}\nCost=Money(30)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Cell\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n"
            );
            let compiled = compile_ini("queued-paid-projection.ini", &ini).unwrap();
            let actor_type = compiled.symbols.template("Actor").unwrap();
            let ability = compiled.symbols.ability("Act").unwrap();
            let money = compiled.symbols.counter("Money").unwrap();
            let done = compiled.symbols.counter("Done").unwrap();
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
            let (_, operation) = sim
                .step_with_ability_receipt(&[Command::RequestAbility {
                    house: HouseId(0),
                    caster: actor,
                    ability,
                }])
                .unwrap();
            let operation = operation.unwrap();
            let mut cast = None;
            for _ in 0..10 {
                cast = sim
                    .observe_production_operation(HouseId(0), operation)
                    .and_then(|view| view.cast);
                if cast.is_some() {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            let (caster, cast) = cast.expect("queued cast awaits selection");
            let snapshot = sim.cast_session(caster, cast).unwrap();
            let expected_paid = if mode == "PayOnCast" { 0 } else { 30 };
            assert_eq!(snapshot.paid, expected_paid, "{scope} {mode}");
            assert_eq!(sim.counter(account, money), Some(50 - expected_paid));
            sim.step(&[Command::SelectAbilityTarget {
                house: HouseId(0),
                caster,
                cast,
                target: engine_sim::AbilityTarget::Cell(CellCoord { x: 3, y: 3 }),
            }])
            .unwrap();
            assert_eq!(sim.counter(account, money), Some(20), "{scope} {mode}");
            assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(1));
            assert!(
                sim.observe_production_operation(HouseId(0), operation)
                    .is_none()
            );
        }
    }
}
