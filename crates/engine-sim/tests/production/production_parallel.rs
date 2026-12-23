// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

const RULES: &str = "\
[Counter:Money]
Scope=House
Min=0
Max=100
Initial=100
[Counter:Speed]
Scope=Entity
Min=0
Max=1
Initial=0
[Entity:Factory]
Abilities=Build
Events=Accelerate
[Entity:Unit]
[Event:Accelerate]
Event=OnCounterChanged(Speed)
Effect=Eff_SetModifier(Self,Self,BuildSpeed,2)
[QueueManager:Q]
Concurrency=2
Capacity=3
ExitOffsets=Offset(1,0),Offset(2,0),Offset(3,0)
[Ability:Build]
TriggerMode=Active
QueueManager=Q
ChargeModifier=BuildSpeed
ChargeTime=8
ProduceEntity=Unit
CostMode=Prepay
Cost=Money(10)
";

#[test]
fn parallel_orders_share_capacity_and_recalculate_remaining_work() {
    let compiled = compile_ini("parallel.ini", RULES).unwrap();
    let factory_type = compiled.symbols.template("Factory").unwrap();
    let unit_type = compiled.symbols.template("Unit").unwrap();
    let ability = compiled.symbols.ability("Build").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let speed = compiled.symbols.counter("Speed").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: factory_type,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let factory = sim.entities().next().unwrap();
    let request = || Command::RequestAbility {
        house: HouseId(0),
        caster: factory.into(),
        ability,
    };
    sim.step(&[request(), request(), request(), request()])
        .unwrap();
    let orders = sim.production_queue(factory);
    assert_eq!(orders.len(), 3);
    assert_eq!(orders[0].due_frame, orders[1].due_frame);
    assert!(orders[0].due_frame.is_some());
    assert_eq!(orders[2].due_frame, None);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(70));
    let old_due = orders[0].due_frame.unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(factory),
        counter: speed,
        delta: 1,
    }])
    .unwrap();
    let accelerated = sim.production_queue(factory);
    assert!(accelerated[0].due_frame.unwrap() < old_due);
    assert_eq!(accelerated[0].due_frame, accelerated[1].due_frame);
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.production_queue(factory).is_empty());
    assert_eq!(
        sim.entities()
            .filter(|&entity| sim.template(entity) == Some(unit_type))
            .count(),
        3
    );
}

#[test]
fn zero_speed_suspends_work_and_resuming_keeps_prior_progress() {
    let input = RULES
        .replace("Events=Accelerate", "Events=Accelerate,Resume")
        .replace("BuildSpeed,2)", "BuildSpeed,0)")
        + "\n[Counter:Resume]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Event:Resume]\nEvent=OnCounterChanged(Resume)\nEffect=Eff_SetModifier(Self,Self,BuildSpeed,2)\n";
    let compiled = compile_ini("paused-production.ini", &input).unwrap();
    let factory_type = compiled.symbols.template("Factory").unwrap();
    let ability = compiled.symbols.ability("Build").unwrap();
    let speed = compiled.symbols.counter("Speed").unwrap();
    let resume = compiled.symbols.counter("Resume").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: factory_type,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let factory = sim.entities().next().unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: factory.into(),
        ability,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(factory),
        counter: speed,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.production_queue(factory)[0].due_frame, None);
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.production_queue(factory).len(), 1);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(factory),
        counter: resume,
        delta: 1,
    }])
    .unwrap();
    let due = sim.production_queue(factory)[0].due_frame.unwrap();
    assert!(due - sim.frame() < 4);
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.production_queue(factory).is_empty());
}
