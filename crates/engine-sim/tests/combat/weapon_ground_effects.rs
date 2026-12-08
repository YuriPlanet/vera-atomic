// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support::{setup, spawn};
use engine_map::CellCoord;
use engine_sim::{AbilityTarget, Command, HouseId, ScopeTarget};

#[test]
fn charged_ground_splash_applies_firepower_and_fires_even_without_victims() {
    for sequence in [false, true] {
        for victim in [false, true] {
            let effect = if sequence {
                "Effects=BlastSeq\n[Effect:BlastSeq]\nSequence=BlastLeaf\n[Effect:BlastLeaf]\nOp=Eff_SearchArea(TargetCell,BlastArea,BlastHit)\n"
            } else {
                "Effects=Eff_SearchArea(TargetCell,BlastArea,BlastHit)\n"
            };
            let ini = format!(
                "[Counter:Ammo]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Buff,Fired\n\
[Entity:Victim]\nVitality.MaxHP=100\n\
[Event:Buff]\nEvent=OnSpawn\nEffect=Eff_SetModifier(Self,Self,WeaponDamage,2)\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=8\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[Ability:Shot]\nTriggerMode=Auto\nChargeTime=2\nCooldown=100\nCostMode=PayOnCast\nCost=Ammo(30)\n{effect}\
[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=1\nMaxTargets=256\n[Effect:BlastHit]\nOp=Eff_DealDamage(Target,20,Warhead=Blast)\n"
            );
            let (mut sim, symbols) = setup(&ini);
            let shooter = symbols.template("Shooter").unwrap();
            let target = symbols.template("Victim").unwrap();
            let ammo = symbols.counter("Ammo").unwrap();
            let fired = symbols.counter("Fired").unwrap();
            let mut commands = vec![spawn(shooter, 0, 1, 1)];
            if victim {
                commands.push(spawn(target, 0, 5, 1));
            }
            sim.step(&commands).unwrap();
            let ids: Vec<_> = sim.entities().collect();
            sim.step(&[Command::ForceAttack {
                house: HouseId(0),
                entities: vec![ids[0]],
                target: AbilityTarget::Cell(CellCoord { x: 4, y: 1 }),
            }])
            .unwrap();
            for _ in 0..12 {
                if sim.counter(ScopeTarget::House(HouseId(0)), fired) == Some(1) {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), fired),
                Some(1),
                "sequence={sequence} victim={victim}"
            );
            assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(70));
            if victim {
                assert_eq!(
                    sim.health(ids[1]),
                    Some((60, 100)),
                    "charged splash keeps launch WeaponDamage"
                );
            }
        }
    }
}

#[test]
fn charged_burst_launches_two_ground_targeted_projectiles() {
    let ini = "\
[Counter:Ammo]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Counter:Born]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Fired\n\
[Locomotor:Arc]\nMode=Ballistic\nTrajectory=Arc\nFlightTime=10\nHeight=1\n\
[Entity:Bolt]\nLocomotor=Arc\nEvents=Born,Arrived,Timeout\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[Event:Born]\nEvent=OnSpawn\nEffect=Eff_AddCounter(OwnerHouse,Born,1)\n\
[Event:Arrived]\nEvent=OnReachTarget\nEffect=Eff_DestroyEntity(Self)\n\
[Event:Timeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n\
[SearchArea:Aim]\nRadius=8\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\nBurst=2\nBurstDelay=2\n\
[Ability:Shot]\nTriggerMode=Auto\nChargeTime=2\nCooldown=100\nCostMode=Prepay\nCost=Ammo(30)\nEffects=Eff_SpawnEntity(Bolt)\n";
    let (mut sim, symbols) = setup(ini);
    let shooter = symbols.template("Shooter").unwrap();
    let ammo = symbols.counter("Ammo").unwrap();
    let fired = symbols.counter("Fired").unwrap();
    let born = symbols.counter("Born").unwrap();
    sim.step(&[spawn(shooter, 0, 1, 1)]).unwrap();
    let actor = sim.entities().next().unwrap();
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![actor],
        target: AbilityTarget::Cell(CellCoord { x: 7, y: 1 }),
    }])
    .unwrap();
    for _ in 0..20 {
        if sim.counter(ScopeTarget::House(HouseId(0)), born) == Some(2) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(2));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), born), Some(2));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(40));
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(2));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), born), Some(2));
}
