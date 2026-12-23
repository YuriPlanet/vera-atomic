// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{position, try_sim};
use engine_map::CellCoord;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, ScopeTarget};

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
        let mut sim = try_sim(compiled.rules).unwrap();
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
            caster: actor.into(),
            ability,
        };
        let first_op = sim
            .step_with_ability_receipts(&[request(a)])
            .unwrap()
            .1
            .single(0);
        let second_op = sim
            .step_with_ability_receipts(&[request(b)])
            .unwrap()
            .1
            .single(0);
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
        sim.step(&[Command::SetOperationHold {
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
        sim.step(&[Command::SetOperationHold {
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
[QueueManager:Q]\nScope=Entity\nCapacity=1\n\
[Ability:Act]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=2\nCostMode={mode}\nCost=Money(30)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Cell\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n"
            );
            let compiled = compile_ini("queued-paid-projection.ini", &ini).unwrap();
            let actor_type = compiled.symbols.template("Actor").unwrap();
            let ability = compiled.symbols.ability("Act").unwrap();
            let money = compiled.symbols.counter("Money").unwrap();
            let done = compiled.symbols.counter("Done").unwrap();
            let mut sim = try_sim(compiled.rules).unwrap();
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
            let operation = sim
                .step_with_ability_receipts(&[Command::RequestAbility {
                    house: HouseId(0),
                    caster: actor.into(),
                    ability,
                }])
                .unwrap()
                .1
                .single(0);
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
                stage: 0,
                attempt: 0,
                house: HouseId(0),
                caster: engine_sim::AbilityCaster::Entity(caster),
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
