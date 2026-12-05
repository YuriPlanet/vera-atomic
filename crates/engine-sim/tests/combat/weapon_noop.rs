// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support as pr3_support;

use engine_sim::{Command, HouseId, ScopeTarget};
use pr3_support::{setup, spawn};

#[test]
fn charged_empty_weapon_effect_refunds_and_does_not_fire_or_cool_down() {
    for mode in ["Prepay", "DuringCharge"] {
        let ini = format!(
            "[Counter:Ammo]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Score]\nScope=Entity\nMin=0\nMax=100\nInitial=0\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Fired\n\
[Entity:Target]\nVitality.MaxHP=100\nCounters=Switch,Score\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[Ability:Shot]\nTriggerMode=Auto\nChargeTime=2\nCooldown=100\nCostMode={mode}\nCost=Ammo(30)\nEffects=Eff_AddCounter(Target,Score,Counter(Target,Switch))\n"
        );
        let (mut sim, symbols) = setup(&ini);
        let shooter = symbols.template("Shooter").unwrap();
        let target = symbols.template("Target").unwrap();
        let ammo = symbols.counter("Ammo").unwrap();
        let switch = symbols.counter("Switch").unwrap();
        let score = symbols.counter("Score").unwrap();
        let fired = symbols.counter("Fired").unwrap();
        sim.step(&[spawn(shooter, 0, 1, 1), spawn(target, 1, 3, 1)])
            .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        sim.step(&[]).unwrap();
        sim.step(&[]).unwrap();
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), ammo),
            Some(100),
            "{mode}: empty shot refunds"
        );
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(0));
        assert_eq!(sim.counter(ScopeTarget::Entity(ids[1]), score), Some(0));
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(ids[1]),
            counter: switch,
            delta: 1,
        }])
        .unwrap();
        for _ in 0..8 {
            if sim.counter(ScopeTarget::Entity(ids[1]), score) == Some(1) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.counter(ScopeTarget::Entity(ids[1]), score),
            Some(1),
            "{mode}: no false cooldown"
        );
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(70));
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(1));
    }
}

#[test]
fn empty_intermediate_weapon_stage_can_advance_to_a_real_effect() {
    let ini = "\
[Counter:Ammo]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Score]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Fired\n\
[Entity:Target]\nVitality.MaxHP=100\nCounters=Switch,Score\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[Ability:Shot]\nTriggerMode=Auto\nChargeTime=2\nCooldown=100\nCostMode=PayOnCast\nCost=Ammo(30)\nCastSteps=Empty,Damage\n\
[CastStep:Empty]\nInput=Entity\nEffects=Eff_AddCounter(Target,Score,Counter(Target,Switch))\n\
[CastStep:Damage]\nInput=Entity\nEffects=Eff_DealDamage(Target,10)\n";
    let (mut sim, symbols) = setup(ini);
    let shooter = symbols.template("Shooter").unwrap();
    let target = symbols.template("Target").unwrap();
    let ammo = symbols.counter("Ammo").unwrap();
    let fired = symbols.counter("Fired").unwrap();
    sim.step(&[spawn(shooter, 0, 1, 1), spawn(target, 1, 3, 1)])
        .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    for _ in 0..12 {
        if sim.health(ids[1]) == Some((90, 100)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), Some((90, 100)));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(70));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(1));
}

#[test]
fn pay_on_cast_waits_before_gameplay_then_empty_final_stage_fires_once() {
    let ini = "\
[Counter:Ammo]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Score]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Fired\n\
[Entity:Target]\nVitality.MaxHP=100\nCounters=Switch,Score\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[Ability:Shot]\nTriggerMode=Auto\nChargeTime=2\nCooldown=100\nCostMode=PayOnCast\nCost=Ammo(30)\nCastSteps=Damage,Empty\n\
[CastStep:Damage]\nInput=Entity\nEffects=Eff_DealDamage(Target,10)\n\
[CastStep:Empty]\nInput=Entity\nEffects=Eff_AddCounter(Target,Score,Counter(Target,Switch))\n";
    let (mut sim, symbols) = setup(ini);
    let shooter = symbols.template("Shooter").unwrap();
    let target = symbols.template("Target").unwrap();
    let ammo = symbols.counter("Ammo").unwrap();
    let fired = symbols.counter("Fired").unwrap();
    sim.step(&[spawn(shooter, 0, 1, 1), spawn(target, 1, 3, 1)])
        .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.health(ids[1]),
        Some((100, 100)),
        "an unfunded shot must not commit its first stage"
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(0));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), fired),
        Some(0),
        "unfunded shot must not fire"
    );
    assert_eq!(sim.cast_sessions(ids[0]).len(), 1);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: ammo,
        delta: 30,
    }])
    .unwrap();
    for _ in 0..8 {
        if sim.counter(ScopeTarget::House(HouseId(0)), fired) == Some(1) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(0));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(1));
    assert_eq!(
        sim.health(ids[1]),
        Some((90, 100)),
        "earlier stage is not replayed"
    );
    assert!(sim.cast_sessions(ids[0]).is_empty());
}

#[test]
fn payment_wait_is_checked_before_same_wallet_gameplay_debit() {
    let ini = "\
[Counter:Ammo]\nScope=House\nMin=0\nMax=100\nInitial=5\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Fired\n\
[Entity:Target]\nVitality.MaxHP=100\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[Ability:Shot]\nTriggerMode=Auto\nChargeTime=2\nCooldown=100\nCostMode=PayOnCast\nCost=Ammo(10)\nCastSteps=Commit\n\
[CastStep:Commit]\nInput=Entity\nEffects=Eff_AddCounter(OwnerHouse,Ammo,-1)\n";
    let (mut sim, symbols) = setup(ini);
    sim.step(&[
        spawn(symbols.template("Shooter").unwrap(), 0, 1, 1),
        spawn(symbols.template("Target").unwrap(), 1, 3, 1),
    ])
    .unwrap();
    let ammo = symbols.counter("Ammo").unwrap();
    let fired = symbols.counter("Fired").unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(5));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(0));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: ammo,
        delta: 6,
    }])
    .unwrap();
    for _ in 0..8 {
        if sim.counter(ScopeTarget::House(HouseId(0)), fired) == Some(1) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(0));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(1));
}

#[test]
fn charged_repeated_tag_write_refunds_and_does_not_begin_cooldown() {
    for mode in ["Prepay", "DuringCharge"] {
        let ini = format!(
            "\
[Tag:Marked]\n\
[Counter:Ammo]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Fired\n\
[Entity:Target]\nVitality.MaxHP=100\nCounters=Switch\nTags=Marked\nEvents=Clear\n\
[Event:Clear]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_SetTag(Self,Marked,false)\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[Ability:Shot]\nTriggerMode=Auto\nChargeTime=2\nCooldown=100\nCostMode={mode}\nCost=Ammo(30)\nEffects=Eff_SetTag(Target,Marked,true)\n"
        );
        let (mut sim, symbols) = setup(&ini);
        sim.step(&[
            spawn(symbols.template("Shooter").unwrap(), 0, 1, 1),
            spawn(symbols.template("Target").unwrap(), 1, 3, 1),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let ammo = symbols.counter("Ammo").unwrap();
        let fired = symbols.counter("Fired").unwrap();
        sim.step(&[]).unwrap();
        sim.step(&[]).unwrap();
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), ammo),
            Some(100),
            "{mode}"
        );
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), fired),
            Some(0),
            "{mode}"
        );
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(ids[1]),
            counter: symbols.counter("Switch").unwrap(),
            delta: 1,
        }])
        .unwrap();
        for _ in 0..8 {
            if sim.counter(ScopeTarget::House(HouseId(0)), fired) == Some(1) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), ammo),
            Some(70),
            "{mode}"
        );
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), fired),
            Some(1),
            "{mode}"
        );
    }
}
