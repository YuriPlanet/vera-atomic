// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support as pr3_support;

use engine_sim::{Command, HouseId, ScopeTarget};
use pr3_support::{position, setup, spawn};

#[test]
fn queued_weapon_keeps_its_shooter_for_birth_and_cancels_on_loss() {
    for scope in ["House", "Entity"] {
        for loss in ["none", "despawn", "eca"] {
            let ini = format!(
                "[Counter:Wallet]\nScope=House\nMin=0\nMax=200\nInitial=100\n\
[Entity:Shooter]\nWeapons.Slots=Gun\n\
[Entity:Factory]\nAbilities=Reserve\n\
[Entity:Dummy]\n\
[Entity:Killer]\nAbilities=Destroy\n\
[Entity:Child]\n\
[Entity:Target]\nVitality.MaxHP=100\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[QueueManager:Q]\nScope={scope}\nMode=SingleThread\nCapacity=2\nExitOffsets=Offset(1,0)\n\
[Ability:Shot]\nTriggerMode=Auto\nQueueManager=Q\nChargeTime=4\nCooldown=100\nCostMode=Prepay\nCost=Wallet(30)\nProduceEntity=Child\nEffects=Eff_DealDamage(Target,10)\n\
[Ability:Reserve]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=50\nProduceEntity=Child\n\
[Ability:Destroy]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_DestroyEntity(Target)\n"
            );
            let (mut sim, symbols) = setup(&ini);
            let shooter = symbols.template("Shooter").unwrap();
            let factory = symbols.template("Factory").unwrap();
            let target = symbols.template("Target").unwrap();
            let child = symbols.template("Child").unwrap();
            let dummy = symbols.template("Dummy").unwrap();
            let killer = symbols.template("Killer").unwrap();
            let destroy = symbols.ability("Destroy").unwrap();
            let wallet = symbols.counter("Wallet").unwrap();
            let mut spawns = vec![
                spawn(shooter, 0, 1, 1),
                spawn(factory, 0, 6, 1),
                spawn(target, 1, 3, 1),
            ];
            if loss == "eca" {
                spawns.push(spawn(killer, 0, 10, 1));
            }
            sim.step(&spawns).unwrap();
            let ids: Vec<_> = sim.entities().collect();
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), wallet),
                Some(70),
                "{scope}"
            );
            assert_eq!(sim.health(ids[2]), Some((100, 100)));
            if loss != "none" {
                if loss == "despawn" {
                    sim.step(&[Command::Despawn { entity: ids[0] }, spawn(dummy, 0, 1, 1)])
                        .unwrap();
                } else {
                    sim.step(&[Command::RequestAbility {
                        house: HouseId(0),
                        caster: ids[3],
                        ability: destroy,
                    }])
                    .unwrap();
                    let cast = sim.cast_sessions(ids[3]).into_iter().next().unwrap().id;
                    sim.step(&[Command::SelectAbilityTarget {
                        house: HouseId(0),
                        caster: ids[3],
                        cast,
                        target: engine_sim::AbilityTarget::Entity(ids[0]),
                    }])
                    .unwrap();
                    assert!(!sim.is_alive(ids[0]));
                    sim.step(&[spawn(dummy, 0, 1, 1)]).unwrap();
                }
                let replacement = sim
                    .entities()
                    .find(|&id| sim.template(id) == Some(dummy))
                    .unwrap();
                assert_ne!(replacement, ids[0]);
                for _ in 0..8 {
                    sim.step(&[]).unwrap();
                }
                assert_eq!(
                    sim.counter(ScopeTarget::House(HouseId(0)), wallet),
                    Some(100),
                    "{scope} {loss}: refund exactly once"
                );
                for _ in 0..3 {
                    sim.step(&[]).unwrap();
                }
                assert_eq!(
                    sim.counter(ScopeTarget::House(HouseId(0)), wallet),
                    Some(100)
                );
                assert_eq!(sim.health(ids[2]), Some((100, 100)));
                assert!(!sim.entities().any(|id| sim.template(id) == Some(child)));
                assert!(
                    sim.is_alive(ids[1]),
                    "other factory cannot take over the shot"
                );
            } else {
                for _ in 0..12 {
                    if sim.entities().any(|id| sim.template(id) == Some(child)) {
                        break;
                    }
                    sim.step(&[]).unwrap();
                }
                let born = sim
                    .entities()
                    .find(|&id| sim.template(id) == Some(child))
                    .expect("weapon product");
                assert_eq!(sim.position(born), Some(position(2, 1)), "{scope}");
                assert_eq!(sim.health(ids[2]), Some((90, 100)), "{scope}");
                assert_eq!(
                    sim.counter(ScopeTarget::House(HouseId(0)), wallet),
                    Some(70)
                );
            }
        }
    }
}

#[test]
fn queued_burst_retains_its_seat_and_charges_each_shot() {
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Fired\n\
[Entity:Target]\nVitality.MaxHP=100\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\nBurst=2\nBurstDelay=3\n\
[QueueManager:Q]\nScope=House\nMode=SingleThread\nCapacity=1\n\
[Ability:Shot]\nTriggerMode=Auto\nQueueManager=Q\nChargeTime=2\nCooldown=100\nCostMode=Prepay\nCost=Wallet(10)\nEffects=Eff_DealDamage(Target,10)\n";
    let compiled = engine_schema::compile_ini("queued-burst.ini", ini).unwrap();
    let ability = compiled.symbols.ability("Shot").unwrap();
    let manager = compiled.rules.abilities[ability.0 as usize]
        .queue_manager
        .unwrap();
    let (mut sim, symbols) = setup(ini);
    let shooter = symbols.template("Shooter").unwrap();
    let target = symbols.template("Target").unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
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
    assert_eq!(sim.health(ids[1]), Some((90, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(90)
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(1));
    let order = sim.house_production_queue(HouseId(0), manager);
    assert_eq!(
        order.len(),
        1,
        "burst keeps its queue seat after first shot"
    );
    for _ in 0..10 {
        if sim.health(ids[1]) == Some((80, 100)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(80)
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(2));
    assert!(sim.house_production_queue(HouseId(0), manager).is_empty());
}

#[test]
fn weapon_product_and_effect_wait_together_for_a_free_exit() {
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Entity:Shooter]\nWeapons.Slots=Gun\n\
[Entity:Blocker]\n\
[Entity:Child]\n\
[Entity:Target]\nVitality.MaxHP=100\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
[Ability:Shot]\nTriggerMode=Auto\nQueueManager=Q\nChargeTime=2\nCooldown=100\nCostMode=Prepay\nCost=Wallet(30)\nProduceEntity=Child\nEffects=Eff_DealDamage(Target,10)\n";
    let (mut sim, symbols) = setup(ini);
    let shooter = symbols.template("Shooter").unwrap();
    let blocker = symbols.template("Blocker").unwrap();
    let target = symbols.template("Target").unwrap();
    let child = symbols.template("Child").unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    sim.step(&[
        spawn(shooter, 0, 1, 1),
        spawn(blocker, 0, 2, 1),
        spawn(target, 1, 3, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    for _ in 0..6 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(70)
    );
    assert_eq!(sim.health(ids[2]), Some((100, 100)));
    assert!(!sim.entities().any(|id| sim.template(id) == Some(child)));
    assert_eq!(sim.production_queue(ids[0]).len(), 1);
    sim.step(&[Command::Despawn { entity: ids[1] }]).unwrap();
    for _ in 0..10 {
        if sim.entities().any(|id| sim.template(id) == Some(child)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let child = sim
        .entities()
        .find(|&id| sim.template(id) == Some(child))
        .expect("weapon birth");
    assert_eq!(sim.position(child), Some(position(2, 1)));
    assert_eq!(sim.health(ids[2]), Some((90, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(70)
    );
    assert!(sim.production_queue(ids[0]).is_empty());
}

#[test]
fn weapon_without_exit_offsets_creates_product_at_the_ground_target() {
    let ini = "\
[Counter:Done]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\n\
[Entity:Child]\n\
[SearchArea:Aim]\nRadius=6\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[Ability:Shot]\nTriggerMode=Auto\nChargeTime=2\nCooldown=100\nProduceEntity=Child\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n";
    let (mut sim, symbols) = setup(ini);
    let shooter = symbols.template("Shooter").unwrap();
    let child = symbols.template("Child").unwrap();
    let done = symbols.counter("Done").unwrap();
    sim.step(&[spawn(shooter, 0, 1, 1)]).unwrap();
    let actor = sim.entities().next().unwrap();
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![actor],
        target: engine_sim::AbilityTarget::Cell(engine_map::CellCoord { x: 4, y: 1 }),
    }])
    .unwrap();
    for _ in 0..10 {
        if sim.entities().any(|id| sim.template(id) == Some(child)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let born = sim
        .entities()
        .find(|&id| sim.template(id) == Some(child))
        .expect("weapon product");
    assert_eq!(sim.position(born), Some(position(4, 1)));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(1));
}
