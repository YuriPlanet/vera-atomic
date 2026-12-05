// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support as pr3_support;

use engine_map::CellCoord;
use engine_sim::{AbilityTarget, Command, HouseId, ScopeTarget};
use pr3_support::{position, setup, spawn};

fn shot(extra: &str) -> String {
    format!(
        "[Counter:Ammo]\nScope=House\nMin=0\nMax=100\nInitial=50\n\
[Counter:Done]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Tag:Candidate]\n[Tag:Marked]\n\
[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Fired\n\
[Entity:Child]\n\
[Entity:Victim]\nVitality.MaxHP=100\nTags=Candidate\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=6\n\
[SearchArea:Candidates]\nRadius=6\nIndexTag=Candidate\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[Ability:Shot]\nTriggerMode=Auto\nChargeTime=2\nCooldown=100\nCostMode=PayOnCast\nCost=Ammo(30)\n{extra}"
    )
}

#[test]
fn forced_cell_supports_product_only_and_cast_step_only() {
    for product in [false, true] {
        let extra = if product {
            "ProduceEntity=Child\n"
        } else {
            "CastSteps=Pick\n[CastStep:Pick]\nInput=Cell\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n"
        };
        let (mut sim, symbols) = setup(&shot(extra));
        let shooter = symbols.template("Shooter").unwrap();
        let child = symbols.template("Child").unwrap();
        let ammo = symbols.counter("Ammo").unwrap();
        let done = symbols.counter("Done").unwrap();
        let fired = symbols.counter("Fired").unwrap();
        sim.step(&[spawn(shooter, 0, 1, 1)]).unwrap();
        let actor = sim.entities().next().unwrap();
        sim.step(&[Command::ForceAttack {
            house: HouseId(0),
            entities: vec![actor],
            target: AbilityTarget::Cell(CellCoord { x: 4, y: 1 }),
        }])
        .unwrap();
        for _ in 0..10 {
            if sim.counter(ScopeTarget::House(HouseId(0)), fired) == Some(1) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), fired),
            Some(1),
            "product={product}"
        );
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(20));
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), done),
            Some(i64::from(!product))
        );
        let children: Vec<_> = sim
            .entities()
            .filter(|&id| sim.template(id) == Some(child))
            .collect();
        assert_eq!(children.len(), usize::from(product));
        if product {
            assert_eq!(sim.position(children[0]), Some(position(4, 1)));
        }
    }
}

#[test]
fn forced_cell_cannot_supply_an_unsearched_entity_step_or_charge_the_wallet() {
    let ini = shot(
        "CastSteps=Pick\n[CastStep:Pick]\nInput=Entity\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n",
    );
    let (mut sim, symbols) = setup(&ini);
    let shooter = symbols.template("Shooter").unwrap();
    let ammo = symbols.counter("Ammo").unwrap();
    let done = symbols.counter("Done").unwrap();
    let fired = symbols.counter("Fired").unwrap();
    sim.step(&[spawn(shooter, 0, 1, 1)]).unwrap();
    let actor = sim.entities().next().unwrap();
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![actor],
        target: AbilityTarget::Cell(CellCoord { x: 4, y: 1 }),
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(50));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(0));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(0));
    assert!(sim.cast_sessions(actor).is_empty());
    let victim_type = symbols.template("Victim").unwrap();
    sim.step(&[spawn(victim_type, 1, 3, 1)]).unwrap();
    let victim = sim
        .entities()
        .find(|&id| sim.template(id) == Some(victim_type))
        .unwrap();
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![actor],
        target: AbilityTarget::Entity(victim),
    }])
    .unwrap();
    for _ in 0..8 {
        if sim.counter(ScopeTarget::House(HouseId(0)), fired) == Some(1) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(1));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(1));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(20));
}

#[test]
fn forced_cell_can_resolve_an_entity_step_with_an_authored_search() {
    let ini = shot(
        "Effects=Eff_AddCounter(OwnerHouse,Done,1)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nAutoSearchArea=Candidates\nEffects=Eff_SetTag(Target,Marked,true)\n",
    );
    let (mut sim, symbols) = setup(&ini);
    let shooter = symbols.template("Shooter").unwrap();
    let victim_type = symbols.template("Victim").unwrap();
    let ammo = symbols.counter("Ammo").unwrap();
    let fired = symbols.counter("Fired").unwrap();
    let marked = symbols.tag("Marked").unwrap();
    sim.step(&[spawn(shooter, 0, 1, 1)]).unwrap();
    let actor = sim.entities().next().unwrap();
    sim.step(&[
        spawn(victim_type, 1, 3, 1),
        Command::ForceAttack {
            house: HouseId(0),
            entities: vec![actor],
            target: AbilityTarget::Cell(CellCoord { x: 4, y: 1 }),
        },
    ])
    .unwrap();
    let victim = sim
        .entities()
        .find(|&id| sim.template(id) == Some(victim_type))
        .unwrap();
    for _ in 0..10 {
        if sim.counter(ScopeTarget::House(HouseId(0)), fired) == Some(1) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(sim.has_tag(ScopeTarget::Entity(victim), marked));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(1));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(20));
}
