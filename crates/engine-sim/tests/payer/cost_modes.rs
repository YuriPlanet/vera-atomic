// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{position, try_sim};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, ScopeTarget};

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
        let mut sim = try_sim(compiled.rules).unwrap();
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
            let mut sim = try_sim(compiled.rules).unwrap();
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
