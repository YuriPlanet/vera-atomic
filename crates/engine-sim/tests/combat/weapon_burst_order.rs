// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support as pr3_support;

use engine_sim::{HouseId, ScopeTarget};
use pr3_support::{setup, spawn};

fn scenario(hp: u32) -> String {
    format!(
        "\
[Tag:Victim]\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Fired\n\
[Entity:Target]\nTags=Victim\nVitality.MaxHP={hp}\n\
[Event:Fired]\nEvent=OnFire\nCondition=Cond_HasTag(Target,Victim)\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=5\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\nBurst=2\nBurstDelay=1\n\
[Ability:Shot]\nTriggerMode=Auto\nCooldown=0\nEffects=Eff_DealDamage(Target,10)\n"
    )
}

#[test]
fn lethal_second_shot_notifies_while_its_target_is_still_alive() {
    let (mut sim, symbols) = setup(&scenario(20));
    sim.step(&[
        spawn(symbols.template("Shooter").unwrap(), 0, 1, 1),
        spawn(symbols.template("Target").unwrap(), 1, 3, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let fired = symbols.counter("Fired").unwrap();
    assert_eq!(sim.health(ids[1]), Some((10, 20)));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(1));
    sim.step(&[]).unwrap();
    assert!(!sim.is_alive(ids[1]));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(2));
}

#[test]
fn terminal_burst_shot_cannot_restart_the_same_slot_in_its_frame() {
    let (mut sim, symbols) = setup(&scenario(100));
    sim.step(&[
        spawn(symbols.template("Shooter").unwrap(), 0, 1, 1),
        spawn(symbols.template("Target").unwrap(), 1, 3, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let fired = symbols.counter("Fired").unwrap();
    for expected in 1..=4 {
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), fired),
            Some(expected)
        );
        assert_eq!(sim.health(ids[1]), Some((100 - expected * 10, 100)));
        sim.step(&[]).unwrap();
    }
}
