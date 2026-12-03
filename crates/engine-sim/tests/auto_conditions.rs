// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

#[test]
fn automatic_conditions_wake_on_entity_and_decreasing_house_counter() {
    let ini = "[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=20\n\
        [Counter:HouseGate]\nScope=House\nMin=0\nMax=2\nInitial=1\n\
        [Counter:EntityGate]\nScope=Entity\nMin=0\nMax=2\nInitial=0\n\
        [Entity:Factory]\nComponents=Abilities,Counters\nAbilities=Build\nCounters=EntityGate\n\
        [Entity:Child]\n[QueueManager:Queue]\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
        [Ability:Build]\nTriggerMode=Auto\nQueueManager=Queue\nChargeTime=10\nProduceEntity=Child\n\
        CostMode=Prepay\nCost=Money(10)\n\
        StartCondition=Cond_CounterGTE(Self,EntityGate,1),Cond_CounterLT(OwnerHouse,HouseGate,1)\n";
    let c = compile_ini("auto-conditions.ini", ini).unwrap();
    let factory = c.symbols.template("Factory").unwrap();
    let entity_gate = c.symbols.counter("EntityGate").unwrap();
    let house_gate = c.symbols.counter("HouseGate").unwrap();
    let money = c.symbols.counter("Money").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: factory,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let factory = sim.entities().next().unwrap();
    assert!(sim.production_queue(factory).is_empty());
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(factory),
        counter: entity_gate,
        delta: 1,
    }])
    .unwrap();
    assert!(sim.production_queue(factory).is_empty());
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: house_gate,
        delta: -1,
    }])
    .unwrap();
    assert_eq!(sim.production_queue(factory).len(), 1);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(10));
}
