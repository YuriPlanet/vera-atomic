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
fn direct_and_queued_modes_pay_the_counter_scope_account() {
    for scope in ["House", "Entity"] {
        for mode in ["Prepay", "DuringCharge", "PayOnCast"] {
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
                    "[Counter:Money]\nScope={scope}\nMin=0\nMax=100\nInitial=50\n\
[Counter:Done]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Entity:Actor]\nAbilities=Act\n{mounted}\
[Entity:Unit]\n\
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
[Ability:Act]\nTriggerMode=Active\nChargeTime=4\nCostMode={mode}\nCost=Money(30)\n{operation}"
                );
                let compiled = compile_ini("payer-matrix.ini", &ini).unwrap();
                let actor_type = compiled.symbols.template("Actor").unwrap();
                let unit_type = compiled.symbols.template("Unit").unwrap();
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
                let (_, receipt) = sim
                    .step_with_ability_receipt(&[Command::RequestAbility {
                        house: HouseId(0),
                        caster: actor,
                        ability,
                    }])
                    .unwrap();
                assert!(receipt.is_some(), "{scope} {mode} queued={queued}");
                for _ in 0..12 {
                    if queued && sim.entities().any(|id| sim.template(id) == Some(unit_type))
                        || !queued && sim.counter(ScopeTarget::House(HouseId(0)), done) == Some(1)
                    {
                        break;
                    }
                    sim.step(&[]).unwrap();
                }
                assert_eq!(
                    sim.counter(account, money),
                    Some(20),
                    "{scope} {mode} queued={queued}"
                );
                assert_eq!(
                    sim.entities()
                        .filter(|&id| sim.template(id) == Some(unit_type))
                        .count(),
                    usize::from(queued),
                    "{scope} {mode}"
                );
                assert_eq!(
                    sim.counter(ScopeTarget::House(HouseId(0)), done),
                    Some(i64::from(!queued)),
                    "{scope} {mode}"
                );
                if scope == "House" {
                    assert_eq!(sim.counter(ScopeTarget::House(HouseId(1)), money), Some(50));
                }
            }
        }
    }
}

#[test]
fn instant_weapon_pays_house_or_mounted_entity_account() {
    for scope in ["House", "Entity"] {
        let mounted = if scope == "Entity" {
            "Counters=Money\n"
        } else {
            ""
        };
        let ini = format!(
            "[Counter:Money]\nScope={scope}\nMin=0\nMax=100\nInitial=50\n\
[Entity:Shooter]\nWeapons.Slots=Gun\n{mounted}\
[Entity:Target]\nVitality.MaxHP=100\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[Ability:Shot]\nTriggerMode=Auto\nCooldown=20\nCostMode=PayOnCast\nCost=Money(30)\nEffects=Eff_DealDamage(Target,10)\n"
        );
        let compiled = compile_ini("weapon-payer-matrix.ini", &ini).unwrap();
        let shooter = compiled.symbols.template("Shooter").unwrap();
        let target = compiled.symbols.template("Target").unwrap();
        let money = compiled.symbols.counter("Money").unwrap();
        let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map()).unwrap();
        sim.step(&[
            Command::Spawn {
                template: shooter,
                house: HouseId(0),
                position: position(1, 1),
            },
            Command::Spawn {
                template: target,
                house: HouseId(1),
                position: position(2, 1),
            },
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let account = if scope == "House" {
            ScopeTarget::House(HouseId(0))
        } else {
            ScopeTarget::Entity(ids[0])
        };
        assert_eq!(sim.counter(account, money), Some(20), "{scope}");
        assert_eq!(sim.health(ids[1]), Some((90, 100)), "{scope}");
    }
}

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
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
[Ability:Act]\nTriggerMode=Active\nChargeTime=4\nCostMode={mode}\nCost=Money(40)\n{operation}"
                );
                let compiled = compile_ini("held-payer.ini", &ini).unwrap();
                let actor_type = compiled.symbols.template("Actor").unwrap();
                let unit = compiled.symbols.template("Unit").unwrap();
                let ability = compiled.symbols.ability("Act").unwrap();
                let manager = compiled.rules.abilities[ability.0 as usize].queue_manager;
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
                sim.step(&[Command::SetProductionHold {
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
                sim.step(&[Command::SetProductionHold {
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
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=2\nExitOffsets=Offset(1,0)\n\
[Ability:Direct]\nTriggerMode=Active\nChargeTime=100\nCostMode=Prepay\nCost=Money(70)\nEffects=Eff_AddCounter(Self,Changes,1)\n\
[Ability:Build]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=100\nCostMode=Prepay\nCost=Money(70)\nProduceEntity=Unit\n"
            );
            let compiled = compile_ini("contended-payer.ini", &ini).unwrap();
            let actor_type = compiled.symbols.template("Actor").unwrap();
            let direct = compiled.symbols.ability("Direct").unwrap();
            let build = compiled.symbols.ability("Build").unwrap();
            let money = compiled.symbols.counter("Money").unwrap();
            let changes = compiled.symbols.counter("Changes").unwrap();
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
            let requests = if direct_first {
                [request(direct), request(build)]
            } else {
                [request(build), request(direct)]
            };
            let (_, receipt) = sim.step_with_ability_receipt(&requests).unwrap();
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
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=2\nExitOffsets=Offset(1,0)\n\
[Ability:Direct]\nTriggerMode=Active\nChargeTime=100\nCostMode=Prepay\nCost=Money(60)\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n\
[Ability:Build]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=100\nCostMode=Prepay\nCost=Money(60)\nProduceEntity=Unit\n"
        );
        let compiled = compile_ini("parallel-payers.ini", &ini).unwrap();
        let actor_type = compiled.symbols.template("Actor").unwrap();
        let direct = compiled.symbols.ability("Direct").unwrap();
        let build = compiled.symbols.ability("Build").unwrap();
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
        sim.step(&[
            Command::RequestAbility {
                house: HouseId(0),
                caster: actor,
                ability: direct,
            },
            Command::RequestAbility {
                house: HouseId(0),
                caster: actor,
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
            operation: engine_sim::OperationId::EntityCast {
                entity: actor,
                cast: sessions[0].id,
            },
        }])
        .unwrap();
        assert_eq!(sim.counter(account, money), Some(90));
        assert!(sim.cast_sessions(actor).is_empty());
        assert_eq!(sim.production_queue(actor).len(), 1);
    }
}

#[test]
fn shared_queue_cancels_when_original_entity_payer_dies_or_changes_owner() {
    for transfer in [false, true] {
        let ini = "\
[Counter:Money]\nScope=Entity\nMin=0\nMax=100\nInitial=100\n\
[Entity:Factory]\nCounters=Money\nAbilities=Build\n\
[Entity:Unit]\n\
[Entity:Captor]\nAbilities=Capture\n\
[QueueManager:Q]\nScope=House\nMode=SingleThread\nCapacity=2\nExitOffsets=Offset(1,0)\n\
[Ability:Build]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=50\nCostMode=Prepay\nCost=Money(30)\nProduceEntity=Unit\n\
[Ability:Capture]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_TransferOwner(Target,CasterHouse)\n";
        let compiled = compile_ini("payer-loss.ini", ini).unwrap();
        let factory = compiled.symbols.template("Factory").unwrap();
        let captor = compiled.symbols.template("Captor").unwrap();
        let unit = compiled.symbols.template("Unit").unwrap();
        let build = compiled.symbols.ability("Build").unwrap();
        let capture = compiled.symbols.ability("Capture").unwrap();
        let manager = compiled.rules.abilities[build.0 as usize]
            .queue_manager
            .unwrap();
        let money = compiled.symbols.counter("Money").unwrap();
        let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map()).unwrap();
        sim.step(&[
            Command::Spawn {
                template: factory,
                house: HouseId(0),
                position: position(1, 1),
            },
            Command::Spawn {
                template: factory,
                house: HouseId(0),
                position: position(4, 1),
            },
            Command::Spawn {
                template: captor,
                house: HouseId(1),
                position: position(6, 1),
            },
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let payer = ids[0];
        let fallback = ids[1];
        let (_, operation) = sim
            .step_with_ability_receipt(&[Command::RequestAbility {
                house: HouseId(0),
                caster: payer,
                ability: build,
            }])
            .unwrap();
        let operation = operation.unwrap();
        assert_eq!(sim.counter(ScopeTarget::Entity(payer), money), Some(70));
        assert_eq!(sim.counter(ScopeTarget::Entity(fallback), money), Some(100));
        let order = sim.house_production_queue(HouseId(0), manager)[0];
        assert_eq!(order.initiator_house, HouseId(0));
        assert_eq!(order.payer, Some(ScopeTarget::Entity(payer)));
        if transfer {
            sim.step(&[Command::RequestAbility {
                house: HouseId(1),
                caster: ids[2],
                ability: capture,
            }])
            .unwrap();
            let cast = sim.cast_sessions(ids[2]).into_iter().next().unwrap().id;
            sim.step(&[Command::SelectAbilityTarget {
                house: HouseId(1),
                caster: ids[2],
                cast,
                target: engine_sim::AbilityTarget::Entity(payer),
            }])
            .unwrap();
            assert_eq!(sim.owner(payer), Some(HouseId(1)));
            assert_eq!(
                sim.counter(ScopeTarget::Entity(payer), money),
                Some(100),
                "refund stays on original entity"
            );
        } else {
            sim.step(&[Command::Despawn { entity: payer }]).unwrap();
            sim.step(&[Command::Spawn {
                template: factory,
                house: HouseId(0),
                position: position(1, 1),
            }])
            .unwrap();
            let replacement = sim
                .entities()
                .find(|&id| sim.position(id) == Some(position(1, 1)))
                .unwrap();
            assert_ne!(replacement, payer);
            assert_eq!(
                sim.counter(ScopeTarget::Entity(replacement), money),
                Some(100),
                "replacement must not receive the old refund"
            );
        }
        assert!(
            sim.observe_production_operation(HouseId(0), operation)
                .is_none()
        );
        assert!(sim.house_production_queue(HouseId(0), manager).is_empty());
        assert_eq!(sim.counter(ScopeTarget::Entity(fallback), money), Some(100));
        for _ in 0..55 {
            sim.step(&[]).unwrap();
        }
        assert!(!sim.entities().any(|id| sim.template(id) == Some(unit)));
    }
}

#[test]
fn shared_queue_handover_keeps_the_living_original_entity_payer() {
    let ini = "\
[Tag:HostTag]\n\
[Counter:Money]\nScope=Entity\nMin=0\nMax=100\nInitial=100\n\
[Counter:Enter]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Entity:Factory]\nCounters=Money,Enter\nAbilities=Build\nEvents=EnterEvent\n\
[Entity:Host]\nTags=HostTag\nContainer.Capacity=1\n\
[Entity:Unit]\n\
[SearchArea:HostArea]\nRadius=3\nMaxTargets=1\nIndexTag=HostTag\n\
[Effect:Load]\nOp=Eff_EnterContainer(Self,Target)\n\
[Event:EnterEvent]\nEvent=OnCounterChanged(Enter)\nEffect=Eff_SearchArea(Self,HostArea,Load)\n\
[QueueManager:Q]\nScope=House\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
[Ability:Build]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=8\nCostMode=DuringCharge\nCost=Money(40)\nProduceEntity=Unit\n";
    let compiled = compile_ini("payer-handover.ini", ini).unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let host = compiled.symbols.template("Host").unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let ability = compiled.symbols.ability("Build").unwrap();
    let manager = compiled.rules.abilities[ability.0 as usize]
        .queue_manager
        .unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let enter = compiled.symbols.counter("Enter").unwrap();
    let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map()).unwrap();
    sim.step(&[
        Command::Spawn {
            template: factory,
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: factory,
            house: HouseId(0),
            position: position(5, 1),
        },
        Command::Spawn {
            template: host,
            house: HouseId(0),
            position: position(2, 1),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let payer = ids[0];
    let replacement_factory = ids[1];
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: payer,
        ability,
    }])
    .unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(payer),
        counter: enter,
        delta: 1,
    }])
    .unwrap();
    assert!(sim.is_alive(payer));
    assert!(sim.position(payer).is_none());
    let orders = sim.house_production_queue(HouseId(0), manager);
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].payer, Some(ScopeTarget::Entity(payer)));
    for _ in 0..15 {
        if sim.entities().any(|id| sim.template(id) == Some(unit)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let product = sim
        .entities()
        .find(|&id| sim.template(id) == Some(unit))
        .expect("replacement factory completes order");
    assert_eq!(sim.position(product), Some(position(6, 1)));
    assert_eq!(sim.counter(ScopeTarget::Entity(payer), money), Some(60));
    assert_eq!(
        sim.counter(ScopeTarget::Entity(replacement_factory), money),
        Some(100)
    );
    assert!(sim.house_production_queue(HouseId(0), manager).is_empty());
}

#[test]
fn missing_entity_counter_mount_reports_template_and_ability_at_initialization() {
    for entry in ["direct", "queue", "weapon"] {
        let (mount, operation) = match entry {
            "direct" => (
                "Abilities=Act\n",
                "Effects=Eff_AddCounter(OwnerHouse,Done,1)\n",
            ),
            "queue" => ("Abilities=Act\n", "QueueManager=Q\nProduceEntity=Unit\n"),
            _ => ("Weapons.Slots=Gun\n", "Effects=Eff_DealDamage(Target,1)\n"),
        };
        let trigger = if entry == "weapon" { "Auto" } else { "Active" };
        let mode = if entry == "weapon" {
            "PayOnCast"
        } else {
            "Prepay"
        };
        let ini = format!(
            "[Counter:Money]\nScope=Entity\nMin=0\nMax=100\nInitial=50\n\
[Counter:Done]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Actor]\n{mount}\
[Entity:Unit]\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Act\nSearchArea=Aim\n\
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
[Ability:Act]\nTriggerMode={trigger}\nCooldown=10\nCostMode={mode}\nCost=Money(30)\n{operation}"
        );
        let compiled = compile_ini("unmounted-payer.ini", &ini).unwrap();
        let actor = compiled.symbols.template("Actor").unwrap();
        let ability = compiled.symbols.ability("Act").unwrap();
        let error = Sim::try_new_on_map(compiled.rules, houses(), map())
            .err()
            .expect("entity payer must be explicitly mounted");
        assert!(error.details.iter().any(|detail| {
            detail.subject == engine_sim::RuntimeUnsupported::Entity(actor)
                && matches!(detail.reason, engine_sim::RuntimeUnsupportedReason::Ability(id, field)
                    if id == ability && field.contains("Cost"))
        }), "{entry}: {error:?}");
    }
}
