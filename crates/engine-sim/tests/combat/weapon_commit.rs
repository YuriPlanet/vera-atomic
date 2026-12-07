// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support as pr3_support;

use engine_sim::{Command, HouseId, ScopeTarget};
use pr3_support::{setup, spawn};

#[test]
fn lethal_first_stage_commits_a_paid_shot_and_preserves_cooldown() {
    for mode in ["Prepay", "DuringCharge", "PayOnCast"] {
        for insufficient in [false, true] {
            if insufficient && mode != "PayOnCast" {
                continue;
            }
            let initial = if insufficient { 0 } else { 100 };
            let ini = format!(
                "[Counter:Ammo]\nScope=House\nMin=0\nMax=200\nInitial={initial}\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Fired\n\
[Entity:Target]\nVitality.MaxHP=10\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[Ability:Shot]\nTriggerMode=Auto\nChargeTime=2\nCooldown=10\nCostMode={mode}\nCost=Ammo(30)\nCastSteps=Damage,After\n\
[CastStep:Damage]\nInput=Entity\nEffects=Eff_DealDamage(Target,20)\n\
[CastStep:After]\nInput=Entity\nEffects=Eff_AddCounter(OwnerHouse,Fired,1)\n"
            );
            let (mut sim, symbols) = setup(&ini);
            let shooter = symbols.template("Shooter").unwrap();
            let target = symbols.template("Target").unwrap();
            let ammo = symbols.counter("Ammo").unwrap();
            let fired = symbols.counter("Fired").unwrap();
            sim.step(&[spawn(shooter, 0, 1, 1), spawn(target, 1, 3, 1)])
                .unwrap();
            let ids: Vec<_> = sim.entities().collect();
            if insufficient {
                for _ in 0..6 {
                    sim.step(&[]).unwrap();
                }
                assert!(
                    sim.is_alive(ids[1]),
                    "unfunded PayOnCast cannot deal free damage"
                );
                assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(0));
                sim.step(&[Command::AddCounter {
                    target: ScopeTarget::House(HouseId(0)),
                    counter: ammo,
                    delta: 30,
                }])
                .unwrap();
            }
            for _ in 0..8 {
                if !sim.is_alive(ids[1]) {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            assert!(!sim.is_alive(ids[1]), "{mode}");
            let balance = if insufficient { 0 } else { 70 };
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), ammo),
                Some(balance),
                "{mode}"
            );
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), fired),
                Some(1),
                "{mode}"
            );
            assert!(sim.cast_sessions(ids[0]).is_empty());
            let mut next = vec![spawn(target, 1, 3, 1)];
            if insufficient {
                next.push(Command::AddCounter {
                    target: ScopeTarget::House(HouseId(0)),
                    counter: ammo,
                    delta: 30,
                });
            }
            sim.step(&next).unwrap();
            let replacement = sim
                .entities()
                .find(|&id| sim.template(id) == Some(target))
                .unwrap();
            assert_ne!(replacement, ids[1]);
            for _ in 0..5 {
                sim.step(&[]).unwrap();
                assert!(
                    sim.is_alive(replacement),
                    "{mode}: committed shot must enter cooldown"
                );
            }
            for _ in 0..15 {
                if !sim.is_alive(replacement) {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            assert!(
                !sim.is_alive(replacement),
                "{mode}: another shot resumes after cooldown"
            );
            assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(2));
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), ammo),
                Some(if insufficient { 0 } else { 40 })
            );
        }
    }
}

#[test]
fn stop_after_effectful_stage_finishes_the_paid_shot_before_next_cooldown() {
    for mode in ["Prepay", "DuringCharge", "PayOnCast"] {
        let ini = format!(
            "[Tag:Never]\n\
[Counter:Ammo]\nScope=House\nMin=0\nMax=200\nInitial=100\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Fired\n\
[Entity:Target]\nVitality.MaxHP=100\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=4\n\
[SearchArea:Missing]\nRadius=1\nIndexTag=Never\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[Ability:Shot]\nTriggerMode=Auto\nChargeTime=2\nCooldown=10\nCostMode={mode}\nCost=Ammo(30)\nCastSteps=Damage,Wait\n\
[CastStep:Damage]\nInput=Entity\nEffects=Eff_DealDamage(Target,10)\n\
[CastStep:Wait]\nInput=Entity\nAutoSearchArea=Missing\nEffects=Eff_AddCounter(OwnerHouse,Fired,1)\n"
        );
        let (mut sim, symbols) = setup(&ini);
        let shooter = symbols.template("Shooter").unwrap();
        let target = symbols.template("Target").unwrap();
        let ammo = symbols.counter("Ammo").unwrap();
        let fired = symbols.counter("Fired").unwrap();
        sim.step(&[spawn(shooter, 0, 1, 1), spawn(target, 1, 3, 1)])
            .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        for _ in 0..10 {
            if sim.health(ids[1]) == Some((90, 100)) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.health(ids[1]), Some((90, 100)), "{mode}");
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), ammo),
            Some(70),
            "{mode}"
        );
        sim.step(&[Command::Stop {
            house: HouseId(0),
            entities: vec![ids[0]],
        }])
        .unwrap();
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), ammo),
            Some(70),
            "{mode}: no refund after effect"
        );
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), fired),
            Some(1),
            "{mode}: fire recorded once"
        );
        for _ in 0..5 {
            sim.step(&[]).unwrap();
            assert_eq!(
                sim.health(ids[1]),
                Some((90, 100)),
                "{mode}: cooldown prevents another shot"
            );
        }
        for _ in 0..15 {
            if sim.health(ids[1]) == Some((80, 100)) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.health(ids[1]),
            Some((80, 100)),
            "{mode}: next shot can begin"
        );
    }
}

#[test]
fn first_stage_payment_and_inner_enqueue_compete_atomically_for_same_funds() {
    let ini = "\
[Counter:Ammo]\nScope=House\nMin=0\nMax=100\nInitial=30\n\
[Counter:Done]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nAbilities=Research\nWeapons.Slots=Gun\nEvents=Fired\n\
[Entity:Target]\nVitality.MaxHP=100\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\n\
[Ability:Research]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=20\nCostMode=Prepay\nCost=Ammo(30)\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n\
[Ability:Shot]\nTriggerMode=Auto\nChargeTime=2\nCooldown=100\nCostMode=PayOnCast\nCost=Ammo(30)\nCastSteps=Commit\n\
[CastStep:Commit]\nInput=Entity\nEffects=Eff_EnqueueAbility(Self,Research),Eff_AddCounter(OwnerHouse,Done,1)\n";
    for independent_effect in [false, true] {
        let ini = if independent_effect {
            ini.to_owned()
        } else {
            ini.replace(
                "Eff_EnqueueAbility(Self,Research),Eff_AddCounter(OwnerHouse,Done,1)",
                "Eff_EnqueueAbility(Self,Research)",
            )
        };
        let (mut sim, symbols) = setup(&ini);
        sim.step(&[
            spawn(symbols.template("Shooter").unwrap(), 0, 1, 1),
            spawn(symbols.template("Target").unwrap(), 1, 3, 1),
        ])
        .unwrap();
        let actor = sim.entities().next().unwrap();
        for _ in 0..8 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.production_queue(actor).is_empty());
        for (name, expected) in [
            ("Ammo", if independent_effect { 0 } else { 30 }),
            ("Done", i64::from(independent_effect)),
            ("Fired", i64::from(independent_effect)),
        ] {
            assert_eq!(
                sim.counter(
                    ScopeTarget::House(HouseId(0)),
                    symbols.counter(name).unwrap()
                ),
                Some(expected),
                "{name}: independent_effect={independent_effect}"
            );
        }
    }
}
