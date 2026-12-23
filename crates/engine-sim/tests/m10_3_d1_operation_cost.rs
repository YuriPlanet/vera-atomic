// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 D1: per-shot and per-operation cost frequency share one payment record.
use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};

const LAYER: &str = r#"
[Tag:Victim]

[Counter:Wallet]
Scope=House
Min=0
Max=100
Initial=100

[Counter:Payload]
Scope=Entity
Min=0
Max=1
Initial=1

[Counter:Shots]
Scope=House
Min=0
Max=100
Initial=0

[Entity:Target]
Vitality.MaxHP=100
Tags=Victim
"#;

fn setup(extra: &str) -> (Sim, Symbols) {
    let compiled = compile_ini("d1.ini", &format!("{LAYER}\n{extra}")).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..16)
                .flat_map(|x| {
                    (0..16).map(move |y| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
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
    );
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    (sim, compiled.symbols)
}

fn spawn(symbols: &Symbols, name: &str, house: u32, x: i64) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((x << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

#[test]
fn five_shot_strafe_charges_once_and_finishes_after_payload_reaches_zero() {
    let (mut sim, symbols) = setup(
        "\
[Entity:Caster]\nCounters=Payload\nAbilities=Strike\nEvents=Fired\n\
[Event:Fired]\nEvent=OnFire\nCondition=Cond_HasTag(Target,Victim)\nEffect=Eff_AddCounter(OwnerHouse,Shots,1)\n\
[SearchArea:Aim]\nRadius=5\n\
[Ability:Strike]\nTriggerMode=Auto\nSearchArea=Aim\nBurst=5\nBurstDelay=1\nCooldown=100\nCostMode=PayOnCast\nCostScope=Operation\nCost=Payload(1)\nEffects=Eff_DealDamage(Target,10)\n",
    );
    sim.step(&[
        spawn(&symbols, "Caster", 0, 1),
        spawn(&symbols, "Target", 1, 3),
    ])
    .unwrap();
    let caster = sim.entities().next().unwrap();
    let payload = symbols.counter("Payload").unwrap();
    let shots = symbols.counter("Shots").unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(caster), payload), Some(0));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), shots), Some(5));
    let target = sim.entities().find(|&id| id != caster).unwrap();
    assert_eq!(sim.health(target), Some((50, 100)));
}

#[test]
fn active_prepay_burst_and_batched_during_charge_supply_charge_once() {
    for (ability, payment, charge) in [("Volley", "Prepay", 0), ("Supply", "DuringCharge", 4)] {
        let rules = format!(
            "\
[Entity:Caster]\nCounters=Payload\nAbilities={ability}\n\
[Ability:{ability}]\nTriggerMode=Active\nBurst=2\nBurstDelay=2\nChargeTime={charge}\nCooldown=100\nCostMode={payment}\nCostScope=Operation\nCost=Wallet(10)\nEffects=Eff_AddCounter(OwnerHouse,Shots,1)\n"
        );
        let (mut sim, symbols) = setup(&rules);
        sim.step(&[spawn(&symbols, "Caster", 0, 1)]).unwrap();
        let caster = sim.entities().next().unwrap();
        let shots = symbols.counter("Shots").unwrap();
        let wallet = ScopeTarget::House(HouseId(0));
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: caster.into(),
            ability: symbols.ability(ability).unwrap(),
        }])
        .unwrap();
        for _ in 0..20 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.counter(wallet, shots), Some(2), "{ability}");
        assert_eq!(
            sim.counter(wallet, symbols.counter("Wallet").unwrap()),
            Some(90),
            "{ability}"
        );
    }
}

#[test]
fn shot_scope_keeps_charging_each_burst_commit() {
    let (mut sim, symbols) = setup(
        "\
[Entity:Caster]\nCounters=Payload\nAbilities=Strike\n\
[Ability:Strike]\nTriggerMode=Active\nBurst=2\nBurstDelay=1\nChargeTime=0\nCooldown=100\nCostMode=Prepay\nCostScope=Shot\nCost=Wallet(10)\nEffects=Eff_AddCounter(OwnerHouse,Shots,1)\n",
    );
    sim.step(&[spawn(&symbols, "Caster", 0, 1)]).unwrap();
    let caster = sim.entities().next().unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability: symbols.ability("Strike").unwrap(),
    }])
    .unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            symbols.counter("Shots").unwrap()
        ),
        Some(2)
    );
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            symbols.counter("Wallet").unwrap()
        ),
        Some(80)
    );
}
