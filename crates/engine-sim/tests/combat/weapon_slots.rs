// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support as pr3_support;

use engine_sim::{Command, HouseId, ScopeTarget};
use pr3_support::{setup, spawn};

#[test]
fn two_charging_slots_run_independently_and_cancel_only_unfinished_shots() {
    for cancel in [false, true] {
        let ini = "\
[Tag:Enabled]\n\
[Counter:Wallet]\nScope=Entity\nMin=0\nMax=100\nInitial=100\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=First,Second\nCounters=Wallet,Switch\nTags=Enabled\nEvents=Disable,Fired\n\
[Entity:Target]\nVitality.MaxHP=100\n\
[Event:Disable]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_SetTag(Self,Enabled,false)\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:First]\nAbility=ShotA\nSearchArea=Aim\n\
[WeaponSlot:Second]\nAbility=ShotB\nSearchArea=Aim\n\
[Ability:ShotA]\nTriggerMode=Auto\nChargeTime=5\nCooldown=100\nStartCondition=Cond_HasTag(Self,Enabled)\nCostMode=Prepay\nCost=Wallet(10)\nEffects=Eff_DealDamage(Target,10)\n\
[Ability:ShotB]\nTriggerMode=Auto\nChargeTime=5\nCooldown=100\nStartCondition=Cond_HasTag(Self,Enabled)\nCostMode=Prepay\nCost=Wallet(10)\nEffects=Eff_DealDamage(Target,20)\n";
        let (mut sim, symbols) = setup(ini);
        let shooter = symbols.template("Shooter").unwrap();
        let target = symbols.template("Target").unwrap();
        let a = symbols.ability("ShotA").unwrap();
        let b = symbols.ability("ShotB").unwrap();
        let wallet = symbols.counter("Wallet").unwrap();
        let switch = symbols.counter("Switch").unwrap();
        let fired = symbols.counter("Fired").unwrap();
        sim.step(&[spawn(shooter, 0, 1, 1), spawn(target, 1, 3, 1)])
            .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        sim.step(&[]).unwrap();
        let sessions = sim.cast_sessions(ids[0]);
        assert_eq!(
            sessions.len(),
            2,
            "second slot may charge while first slot is busy"
        );
        assert!(sessions.iter().any(|session| session.ability == a));
        assert!(sessions.iter().any(|session| session.ability == b));
        assert_ne!(sessions[0].id, sessions[1].id);
        assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), wallet), Some(80));
        for _ in 0..8 {
            if sim.health(ids[1]) != Some((100, 100)) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.health(ids[1]),
            Some((90, 100)),
            "first slot settles first"
        );
        if cancel {
            sim.step(&[
                Command::AddCounter {
                    target: ScopeTarget::Entity(ids[0]),
                    counter: switch,
                    delta: 1,
                },
                Command::Stop {
                    house: HouseId(0),
                    entities: vec![ids[0]],
                },
            ])
            .unwrap();
        } else {
            for _ in 0..5 {
                if sim.health(ids[1]) == Some((70, 100)) {
                    break;
                }
                sim.step(&[]).unwrap();
            }
        }
        assert_eq!(
            sim.health(ids[1]),
            Some((if cancel { 90 } else { 70 }, 100))
        );
        assert_eq!(
            sim.counter(ScopeTarget::Entity(ids[0]), wallet),
            Some(if cancel { 90 } else { 80 })
        );
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), fired),
            Some(if cancel { 1 } else { 2 })
        );
        assert!(sim.cast_sessions(ids[0]).is_empty());
    }
}

#[test]
fn full_primary_weapon_queue_does_not_starve_an_independent_secondary_slot() {
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Research]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nAbilities=Research\nWeapons.Slots=First,Second\n\
[Entity:Target]\nVitality.MaxHP=100\n\
[SearchArea:Aim]\nRadius=4\n\
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\n\
[WeaponSlot:First]\nAbility=QueuedShot\nSearchArea=Aim\n\
[WeaponSlot:Second]\nAbility=IndependentShot\nSearchArea=Aim\n\
[Ability:Research]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=100\nEffects=Eff_AddCounter(OwnerHouse,Research,1)\n\
[Ability:QueuedShot]\nTriggerMode=Auto\nQueueManager=Q\nChargeTime=2\nCostMode=Prepay\nCost=Wallet(10)\nEffects=Eff_DealDamage(Target,10)\n\
[Ability:IndependentShot]\nTriggerMode=Auto\nCooldown=100\nCostMode=Prepay\nCost=Wallet(20)\nEffects=Eff_DealDamage(Target,20)\n";
    let (mut sim, symbols) = setup(ini);
    sim.step(&[spawn(symbols.template("Shooter").unwrap(), 0, 1, 1)])
        .unwrap();
    let shooter = sim.entities().next().unwrap();
    let (_, receipt) = sim
        .step_with_ability_receipt(&[
            Command::RequestAbility {
                house: HouseId(0),
                caster: shooter,
                ability: symbols.ability("Research").unwrap(),
            },
            spawn(symbols.template("Target").unwrap(), 1, 3, 1),
        ])
        .unwrap();
    assert!(receipt.is_some());
    let target = sim.entities().find(|&entity| entity != shooter).unwrap();
    for _ in 0..4 {
        if sim.health(target) == Some((80, 100)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(target), Some((80, 100)));
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            symbols.counter("Wallet").unwrap()
        ),
        Some(80)
    );
    assert_eq!(sim.production_queue(shooter).len(), 1);
}

#[test]
fn shared_queue_last_seat_loser_reselects_its_other_slot_next_frame() {
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=First,Second\nEvents=Fired\n\
[Entity:Target]\nVitality.MaxHP=100\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=5\n\
[QueueManager:Q]\nScope=House\nMode=SingleThread\nCapacity=1\n\
[WeaponSlot:First]\nAbility=QueuedShot\nSearchArea=Aim\n\
[WeaponSlot:Second]\nAbility=IndependentShot\nSearchArea=Aim\n\
[Ability:QueuedShot]\nTriggerMode=Auto\nQueueManager=Q\nChargeTime=10\nCooldown=100\nCostMode=Prepay\nCost=Wallet(10)\nEffects=Eff_DealDamage(Target,10)\n\
[Ability:IndependentShot]\nTriggerMode=Auto\nCooldown=100\nCostMode=Prepay\nCost=Wallet(20)\nEffects=Eff_DealDamage(Target,20)\n";
    let compiled = engine_schema::compile_ini("queue-race.ini", ini).unwrap();
    let queued = compiled.symbols.ability("QueuedShot").unwrap();
    let manager = compiled.rules.abilities[queued.0 as usize]
        .queue_manager
        .unwrap();
    let (mut sim, symbols) = setup(ini);
    let shooter = symbols.template("Shooter").unwrap();
    sim.step(&[
        spawn(shooter, 0, 1, 1),
        spawn(shooter, 0, 1, 2),
        spawn(symbols.template("Target").unwrap(), 1, 3, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let wallet = symbols.counter("Wallet").unwrap();
    let fired = symbols.counter("Fired").unwrap();
    let first_order = sim.house_production_queue(HouseId(0), manager)[0].id;
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(90)
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(0));
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(ids[2]), Some((60, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(50)
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(2));
    for _ in 0..15 {
        if sim.counter(ScopeTarget::House(HouseId(0)), fired) == Some(3) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[2]), Some((50, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(40)
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(3));
    let new_order = sim.house_production_queue(HouseId(0), manager);
    assert_eq!(new_order.len(), 1);
    assert_ne!(new_order[0].id, first_order);
    sim.step(&[Command::Stop {
        house: HouseId(0),
        entities: vec![ids[1]],
    }])
    .unwrap();
    assert!(sim.house_production_queue(HouseId(0), manager).is_empty());
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(50)
    );
}
