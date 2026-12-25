// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (-10..=10)
                .flat_map(|y| {
                    (-10..=10).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}

fn spawn(sim: &mut Sim, symbols: &engine_schema::Symbols, name: &str, house: u32, x: i32, y: i32) {
    sim.step(&[Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
        },
    }])
    .unwrap();
}

fn setup() -> (Sim, engine_schema::Symbols) {
    let ini = "[Counter:EngagedTicks]\nScope=Entity\nMin=0\nMax=1000\nInitial=0\n[Condition:Engaged]\nOp=Cond_WeaponEngaged(Self)\n[Condition:NotEngaged]\nNot=Engaged\n[Entity:Shooter]\nCounters=EngagedTicks\nEvents=TickUp,TickDown\nAbilities=Fire\n[Entity:Target]\nVitality.MaxHP=1000\n[SearchArea:Range]\nRadius=5\n[Ability:Fire]\nTriggerMode=Auto\nSearchArea=Range\nCooldown=4\nBurst=2\nBurstDelay=2\nEffects=Eff_DealDamage(Target,1)\n[Event:TickUp]\nEvent=OnPeriodicTick(1)\nCondition=Engaged\nEffect=Eff_AddCounter(Self,EngagedTicks,1)\n[Event:TickDown]\nEvent=OnPeriodicTick(1)\nCondition=NotEngaged\nEffect=Eff_AddCounter(Self,EngagedTicks,-1)\n";
    let compiled = compile_ini("weapon-engagement.ini", ini).unwrap();
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 0,
            alliance: 1,
        },
    ];
    (
        Sim::try_new_on_map(compiled.rules, houses, map()).unwrap(),
        compiled.symbols,
    )
}

#[test]
fn weapon_engaged_tracks_aiming_rearm_and_lost_targets() {
    let (mut sim, symbols) = setup();
    let counter = symbols.counter("EngagedTicks").unwrap();
    spawn(&mut sim, &symbols, "Shooter", 0, 0, 0);
    let shooter = sim.entities().next().unwrap();
    let value = |sim: &Sim| sim.counter(ScopeTarget::Entity(shooter), counter).unwrap();

    // An allied target is not a weapon target and decays the meter.
    spawn(&mut sim, &symbols, "Target", 0, 2, 0);
    let start = value(&sim);
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(value(&sim), start, "allied contact must not engage");
    let ally = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Target"))
        .unwrap();
    sim.step(&[Command::Despawn { entity: ally }]).unwrap();

    // An enemy in range engages through burst gaps and reload cooldowns.
    spawn(&mut sim, &symbols, "Target", 1, 3, 0);
    let before = value(&sim);
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(value(&sim), before + 10);

    // Teleporting out of range removes the target and decays immediately.
    let out = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Target"))
        .unwrap();
    sim.step(&[Command::Despawn { entity: out }]).unwrap();
    let after_loss = value(&sim);
    assert_eq!(after_loss, before + 9);
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(value(&sim), after_loss - 3);
}

#[test]
fn weapon_engaged_transient_state_stays_out_of_replay_hashes() {
    let (mut left, symbols) = setup();
    let (mut right, _) = setup();
    let counter = symbols.counter("EngagedTicks").unwrap();
    spawn(&mut left, &symbols, "Shooter", 0, 0, 0);
    spawn(&mut right, &symbols, "Shooter", 0, 0, 0);
    let shooter = left.entities().next().unwrap();
    let before = left.counter(ScopeTarget::Entity(shooter), counter).unwrap();
    for _ in 0..5 {
        left.step(&[]).unwrap();
        right.step(&[]).unwrap();
    }
    assert_eq!(
        left.counter(ScopeTarget::Entity(shooter), counter),
        Some(before),
        "no target means weapon cannot engage"
    );
    for _ in 0..20 {
        left.step(&[]).unwrap();
        right.step(&[]).unwrap();
    }
    assert_eq!(left.state_hash(), right.state_hash());
}
