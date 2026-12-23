// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{position, try_sim};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, ScopeTarget};

#[test]
fn credit_wakes_funding_but_does_not_release_manual_hold() {
    for scope in ["House", "Entity"] {
        for mode in ["DuringCharge", "PayOnCast"] {
            for queued in [false, true] {
                let mounted = if scope == "Entity" {
                    "Counters=Money\n"
                } else {
                    ""
                };
                let operation = if queued {
                    "QueueManager=Q\nProduceEntity=Unit\n"
                } else {
                    "Effects=Eff_AddCounter(OwnerHouse,Done,1)\n"
                };
                let ini = format!(
                    "[Counter:Money]\nScope={scope}\nMin=0\nMax=100\nInitial=0\n\
[Counter:Done]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Entity:Actor]\nAbilities=Act\n{mounted}\
[Entity:Unit]\n\
[QueueManager:Q]\nScope=Entity\nCapacity=1\nExitOffsets=Offset(1,0)\n\
[Ability:Act]\nTriggerMode=Active\nChargeTime=4\nCostMode={mode}\nCost=Money(40)\n{operation}"
                );
                let compiled = compile_ini("held-payer.ini", &ini).unwrap();
                let actor_type = compiled.symbols.template("Actor").unwrap();
                let unit = compiled.symbols.template("Unit").unwrap();
                let ability = compiled.symbols.ability("Act").unwrap();
                let manager = compiled.rules.abilities[ability.0 as usize].queue_manager;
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
                let operation = operation.expect("operation admitted before installments");
                for _ in 0..8 {
                    sim.step(&[]).unwrap();
                }
                if queued {
                    let view = sim
                        .observe_production(
                            HouseId(0),
                            engine_sim::UiQueueRef::Entity {
                                entity: actor,
                                manager: manager.unwrap(),
                            },
                        )
                        .unwrap();
                    assert!(view.orders[0].waiting_for_funds, "{scope} {mode}");
                } else {
                    assert!(
                        sim.observe_ability(HouseId(0), actor, ability)
                            .unwrap()
                            .waiting_for_funds,
                        "{scope} {mode}"
                    );
                    if mode == "PayOnCast" {
                        sim.step(&[]).unwrap();
                        assert_eq!(
                            sim.ability_work().attempts,
                            0,
                            "waiting operations must not poll"
                        );
                    }
                }
                sim.step(&[Command::SetOperationHold {
                    house: HouseId(0),
                    operation,
                    held: true,
                }])
                .unwrap();
                sim.step(&[Command::AddCounter {
                    target: account,
                    counter: money,
                    delta: 40,
                }])
                .unwrap();
                for _ in 0..6 {
                    sim.step(&[]).unwrap();
                }
                assert_eq!(
                    sim.counter(account, money),
                    Some(40),
                    "{scope} queued={queued}"
                );
                assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(0));
                assert!(!sim.entities().any(|id| sim.template(id) == Some(unit)));
                sim.step(&[Command::SetOperationHold {
                    house: HouseId(0),
                    operation,
                    held: false,
                }])
                .unwrap();
                for _ in 0..10 {
                    sim.step(&[]).unwrap();
                }
                assert_eq!(
                    sim.counter(account, money),
                    Some(0),
                    "{scope} queued={queued}"
                );
                assert_eq!(
                    sim.counter(ScopeTarget::House(HouseId(0)), done),
                    Some(i64::from(!queued))
                );
                assert_eq!(
                    sim.entities()
                        .filter(|&id| sim.template(id) == Some(unit))
                        .count(),
                    usize::from(queued)
                );
            }
        }
    }
}

#[test]
fn same_frame_direct_and_queue_compete_on_the_resolved_account() {
    for scope in ["House", "Entity"] {
        for direct_first in [true, false] {
            let mount = if scope == "Entity" {
                "Money,Changes"
            } else {
                "Changes"
            };
            let ini = format!(
                "[Counter:Money]\nScope={scope}\nMin=0\nMax=100\nInitial=100\n\
[Counter:Changes]\nScope=Entity\nMin=0\nMax=20\nInitial=0\n\
[Entity:Actor]\nCounters={mount}\nAbilities=Direct,Build\nEvents=Changed\n\
[Entity:Unit]\n\
[Event:Changed]\nEvent=OnCounterChanged(Money)\nEffect=Eff_AddCounter(Self,Changes,1)\n\
[QueueManager:Q]\nScope=Entity\nCapacity=2\nExitOffsets=Offset(1,0)\n\
[Ability:Direct]\nTriggerMode=Active\nChargeTime=100\nCostMode=Prepay\nCost=Money(70)\nEffects=Eff_AddCounter(Self,Changes,1)\n\
[Ability:Build]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=100\nCostMode=Prepay\nCost=Money(70)\nProduceEntity=Unit\n"
            );
            let compiled = compile_ini("contended-payer.ini", &ini).unwrap();
            let actor_type = compiled.symbols.template("Actor").unwrap();
            let direct = compiled.symbols.ability("Direct").unwrap();
            let build = compiled.symbols.ability("Build").unwrap();
            let money = compiled.symbols.counter("Money").unwrap();
            let changes = compiled.symbols.counter("Changes").unwrap();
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
            let requests = if direct_first {
                [request(direct), request(build)]
            } else {
                [request(build), request(direct)]
            };
            let receipt = sim
                .step_with_ability_receipts(&requests)
                .unwrap()
                .1
                .single(0);
            assert!(receipt.is_some(), "{scope} {direct_first}");
            assert_eq!(sim.counter(account, money), Some(30));
            assert_eq!(sim.cast_sessions(actor).len(), usize::from(direct_first));
            assert_eq!(
                sim.production_queue(actor).len(),
                usize::from(!direct_first)
            );
            assert_eq!(
                sim.counter(ScopeTarget::Entity(actor), changes),
                Some(i64::from(scope == "Entity")),
                "only entity-scoped money changes bind Self"
            );
            if !direct_first {
                let order = sim.production_queue(actor)[0];
                assert_eq!(order.initiator_house, HouseId(0));
                assert_eq!(order.payer, Some(account));
            }
            if scope == "House" {
                assert_eq!(
                    sim.counter(ScopeTarget::House(HouseId(1)), money),
                    Some(100)
                );
            }
        }
    }
}

#[test]
fn funded_unrelated_direct_and_queued_operations_do_not_block_each_other() {
    for scope in ["House", "Entity"] {
        let mounted = if scope == "Entity" {
            "Counters=Money\n"
        } else {
            ""
        };
        let ini = format!(
            "[Counter:Money]\nScope={scope}\nMin=0\nMax=200\nInitial=150\n\
[Counter:Done]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Actor]\nAbilities=Direct,Build\n{mounted}\
[Entity:Unit]\n\
[QueueManager:Q]\nScope=Entity\nCapacity=2\nExitOffsets=Offset(1,0)\n\
[Ability:Direct]\nTriggerMode=Active\nChargeTime=100\nCostMode=Prepay\nCost=Money(60)\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n\
[Ability:Build]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=100\nCostMode=Prepay\nCost=Money(60)\nProduceEntity=Unit\n"
        );
        let compiled = compile_ini("parallel-payers.ini", &ini).unwrap();
        let actor_type = compiled.symbols.template("Actor").unwrap();
        let direct = compiled.symbols.ability("Direct").unwrap();
        let build = compiled.symbols.ability("Build").unwrap();
        let money = compiled.symbols.counter("Money").unwrap();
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
        sim.step(&[
            Command::RequestAbility {
                house: HouseId(0),
                caster: actor.into(),
                ability: direct,
            },
            Command::RequestAbility {
                house: HouseId(0),
                caster: actor.into(),
                ability: build,
            },
        ])
        .unwrap();
        assert_eq!(sim.counter(account, money), Some(30), "{scope}");
        let sessions = sim.cast_sessions(actor);
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].ability, direct);
        assert_eq!(sim.production_queue(actor).len(), 1);
        assert_eq!(
            sim.observe_ability(HouseId(0), actor, direct).unwrap().cast,
            Some(sessions[0].id)
        );
        assert!(!sim.observe_ability(HouseId(0), actor, build).unwrap().busy);
        sim.step(&[Command::CancelOperation {
            house: HouseId(0),
            operation: engine_sim::OperationId::Cast {
                caster: actor.into(),
                cast: sessions[0].id,
            },
        }])
        .unwrap();
        assert_eq!(sim.counter(account, money), Some(90));
        assert!(sim.cast_sessions(actor).is_empty());
        assert_eq!(sim.production_queue(actor).len(), 1);
    }
}
