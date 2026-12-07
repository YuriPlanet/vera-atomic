// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support as pr3_support;

use engine_sim::{HouseId, ScopeTarget};
use pr3_support::{setup, spawn};

#[test]
fn instant_and_charged_weapons_pay_house_or_entity_in_each_mode() {
    for scope in ["House", "Entity"] {
        for mode in ["Prepay", "DuringCharge", "PayOnCast"] {
            for charge in [0, 4] {
                for queued in [false, true] {
                    let mount = if scope == "Entity" {
                        "Counters=Wallet\n"
                    } else {
                        ""
                    };
                    let queue = if queued { "QueueManager=Q\n" } else { "" };
                    let ini = format!(
                        "[Counter:Wallet]\nScope={scope}\nMin=0\nMax=100\nInitial=100\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Fired\n{mount}\
[Entity:Target]\nVitality.MaxHP=100\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\n\
[Ability:Shot]\nTriggerMode=Auto\n{queue}ChargeTime={charge}\nCooldown=100\nCostMode={mode}\nCost=Wallet(30)\nEffects=Eff_DealDamage(Target,10)\n"
                    );
                    let (mut sim, symbols) = setup(&ini);
                    let shooter = symbols.template("Shooter").unwrap();
                    let target = symbols.template("Target").unwrap();
                    let wallet = symbols.counter("Wallet").unwrap();
                    let fired = symbols.counter("Fired").unwrap();
                    sim.step(&[spawn(shooter, 0, 1, 1), spawn(target, 1, 3, 1)])
                        .unwrap();
                    let ids: Vec<_> = sim.entities().collect();
                    let account = if scope == "House" {
                        ScopeTarget::House(HouseId(0))
                    } else {
                        ScopeTarget::Entity(ids[0])
                    };
                    if charge == 0 && !queued {
                        assert_eq!(sim.health(ids[1]), Some((90, 100)), "{scope} {mode}");
                        assert!(
                            sim.cast_sessions(ids[0]).is_empty(),
                            "instant weapons have no cross-frame session"
                        );
                    } else if charge > 0 && !queued {
                        assert_eq!(sim.health(ids[1]), Some((100, 100)), "{scope} {mode}");
                        assert_eq!(sim.cast_sessions(ids[0]).len(), 1, "{scope} {mode}");
                    }
                    for _ in 0..12 {
                        if sim.health(ids[1]) == Some((90, 100)) {
                            break;
                        }
                        sim.step(&[]).unwrap();
                    }
                    assert_eq!(
                        sim.health(ids[1]),
                        Some((90, 100)),
                        "{scope} {mode} charge={charge}"
                    );
                    assert_eq!(
                        sim.counter(account, wallet),
                        Some(70),
                        "{scope} {mode} charge={charge}"
                    );
                    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(1));
                    assert!(sim.cast_sessions(ids[0]).is_empty());
                    if scope == "House" {
                        assert_eq!(
                            sim.counter(ScopeTarget::House(HouseId(1)), wallet),
                            Some(100)
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn zero_attack_speed_defers_weapon_and_resumes_after_modifier_change() {
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\nCounters=Switch\nEvents=Freeze,Resume\n\
[Entity:Target]\nVitality.MaxHP=100\n\
[Event:Freeze]\nEvent=OnSpawn\nEffect=Eff_SetModifier(Self,Self,AttackSpeed,0)\n\
[Event:Resume]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_SetModifier(Self,Self,AttackSpeed,2)\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[Ability:Shot]\nTriggerMode=Auto\nChargeTime=4\nCooldown=100\nCostMode=Prepay\nCost=Wallet(30)\nEffects=Eff_DealDamage(Target,10)\n";
    let (mut sim, symbols) = setup(ini);
    let shooter = symbols.template("Shooter").unwrap();
    let target = symbols.template("Target").unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    let switch = symbols.counter("Switch").unwrap();
    sim.step(&[spawn(shooter, 0, 1, 1), spawn(target, 1, 3, 1)])
        .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(100)
    );
    assert!(sim.cast_sessions(ids[0]).is_empty());
    sim.step(&[engine_sim::Command::AddCounter {
        target: ScopeTarget::Entity(ids[0]),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    for _ in 0..12 {
        if sim.health(ids[1]) == Some((90, 100)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), Some((90, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(70)
    );
}

#[test]
fn charged_weapon_waits_for_account_credit_and_retries_once() {
    for scope in ["House", "Entity"] {
        for mode in ["Prepay", "DuringCharge", "PayOnCast"] {
            for charge in [0, 4] {
                let mount = if scope == "Entity" {
                    "Counters=Wallet\n"
                } else {
                    ""
                };
                let ini = format!(
                    "[Counter:Wallet]\nScope={scope}\nMin=0\nMax=100\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\n{mount}\
[Entity:Target]\nVitality.MaxHP=100\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[Ability:Shot]\nTriggerMode=Auto\nChargeTime={charge}\nCooldown=100\nCostMode={mode}\nCost=Wallet(30)\nEffects=Eff_DealDamage(Target,10)\n"
                );
                let (mut sim, symbols) = setup(&ini);
                let shooter = symbols.template("Shooter").unwrap();
                let target = symbols.template("Target").unwrap();
                let wallet = symbols.counter("Wallet").unwrap();
                sim.step(&[spawn(shooter, 0, 1, 1), spawn(target, 1, 3, 1)])
                    .unwrap();
                let ids: Vec<_> = sim.entities().collect();
                let account = if scope == "House" {
                    ScopeTarget::House(HouseId(0))
                } else {
                    ScopeTarget::Entity(ids[0])
                };
                for _ in 0..8 {
                    sim.step(&[]).unwrap();
                }
                assert_eq!(sim.health(ids[1]), Some((100, 100)), "{scope} {mode}");
                assert_eq!(sim.counter(account, wallet), Some(0));
                if mode == "DuringCharge" || mode == "PayOnCast" && charge > 0 {
                    assert_eq!(sim.cast_sessions(ids[0]).len(), 1, "{scope} {mode}");
                }
                sim.step(&[engine_sim::Command::AddCounter {
                    target: account,
                    counter: wallet,
                    delta: 30,
                }])
                .unwrap();
                for _ in 0..12 {
                    if sim.health(ids[1]) == Some((90, 100)) {
                        break;
                    }
                    sim.step(&[]).unwrap();
                }
                assert_eq!(sim.health(ids[1]), Some((90, 100)), "{scope} {mode}");
                assert_eq!(sim.counter(account, wallet), Some(0), "{scope} {mode}");
                assert!(sim.cast_sessions(ids[0]).is_empty());
            }
        }
    }
}
