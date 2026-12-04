// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Account scope and fee modes exercised through authored INI and public commands.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn position(x: i64, y: i64) -> Position {
    let axis = |value| SimFixed::from_bits((value << 32) + (1_i64 << 31));
    Position {
        x: axis(x),
        y: axis(y),
    }
}

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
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
    )
}

fn houses() -> Vec<HouseSetup> {
    (0..2)
        .map(|side| HouseSetup {
            side,
            alliance: side,
        })
        .collect()
}

#[test]
fn shared_parallel_queue_wakes_only_credited_payer_and_preserves_hold() {
    let ini = "\
[Counter:Money]\nScope=Entity\nMin=0\nMax=100\nInitial=0\n\
[Entity:Factory]\nAbilities=Build\nCounters=Money\n\
[Entity:Unit]\n\
[QueueManager:Q]\nScope=House\nMode=MultiThread_Parallel\nConcurrency=2\nCapacity=2\nExitOffsets=Offset(1,0)\n\
[Ability:Build]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=4\nCostMode=DuringCharge\nCost=Money(40)\nProduceEntity=Unit\n";
    let compiled = compile_ini("shared-payer-queue.ini", ini).unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let ability = compiled.symbols.ability("Build").unwrap();
    let manager = compiled.rules.abilities[ability.0 as usize]
        .queue_manager
        .unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map()).unwrap();
    sim.step(&[
        Command::Spawn {
            template: factory,
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: factory,
            house: HouseId(0),
            position: position(4, 1),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let request = |caster| Command::RequestAbility {
        house: HouseId(0),
        caster,
        ability,
    };
    let (_, first) = sim.step_with_ability_receipt(&[request(ids[0])]).unwrap();
    let (_, second) = sim.step_with_ability_receipt(&[request(ids[1])]).unwrap();
    let first = first.expect("first order admitted");
    let second = second.expect("second order admitted");
    assert_ne!(first, second);
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    let queue = sim.house_production_queue(HouseId(0), manager);
    assert_eq!(queue.len(), 2);
    assert_eq!(queue[0].payer, Some(ScopeTarget::Entity(ids[0])));
    assert_eq!(queue[1].payer, Some(ScopeTarget::Entity(ids[1])));
    sim.step(&[Command::SetProductionHold {
        house: HouseId(0),
        operation: first,
        held: true,
    }])
    .unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(ids[1]),
        counter: money,
        delta: 40,
    }])
    .unwrap();
    for _ in 0..12 {
        if sim
            .observe_production_operation(HouseId(0), second)
            .is_none()
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.observe_production_operation(HouseId(0), second)
            .is_none()
    );
    assert!(
        sim.observe_production_operation(HouseId(0), first)
            .unwrap()
            .held
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), money), Some(0));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[1]), money), Some(0));
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == Some(unit))
            .count(),
        1
    );
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(ids[0]),
        counter: money,
        delta: 40,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.observe_production_operation(HouseId(0), first)
            .unwrap()
            .held
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), money), Some(40));
    sim.step(&[Command::SetProductionHold {
        house: HouseId(0),
        operation: first,
        held: false,
    }])
    .unwrap();
    for _ in 0..12 {
        if sim
            .observe_production_operation(HouseId(0), first)
            .is_none()
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.observe_production_operation(HouseId(0), first)
            .is_none()
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), money), Some(0));
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == Some(unit))
            .count(),
        2
    );
}
