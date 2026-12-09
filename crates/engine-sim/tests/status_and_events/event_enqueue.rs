// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};

fn run(initial: i64, adjustment: i64, names: (&str, &str)) -> (Vec<u32>, i64) {
    let ini = format!(
        "[Counter:Money]\nScope=House\nMin=0\nMax=1000\nInitial={initial}\n\
         [Entity:Factory]\nAbilities=BuildA,BuildB\nEvents={},{}\n\
         [Entity:Child]\n[QueueManager:Queue]\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
         [Ability:BuildA]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=10\nProduceEntity=Child\nCostMode=Prepay\nCost=Money(100)\n\
         [Ability:BuildB]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=10\nProduceEntity=Child\nCostMode=Prepay\nCost=Money(100)\n\
         [Event:{}]\nEvent=OnSpawn\nEffect=Eff_EnqueueAbility(Self,BuildA),Eff_AddCounter(OwnerHouse,Money,{adjustment})\n\
         [Event:{}]\nEvent=OnSpawn\nEffect=Eff_EnqueueAbility(Self,BuildB)\n",
        names.0, names.1, names.0, names.1,
    );
    let compiled = compile_ini("event-enqueue.ini", &ini).unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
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
        template: factory,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    let queue = sim
        .production_queue(entity)
        .iter()
        .map(|order| order.ability.0)
        .collect();
    let balance = sim.counter(ScopeTarget::House(HouseId(0)), money).unwrap();
    (queue, balance)
}

#[test]
fn competing_enqueues_are_independent_of_event_names() {
    let first = run(150, 0, ("AFirst", "ZSecond"));
    let renamed = run(150, 0, ("ZFirst", "ASecond"));
    assert_eq!(first, renamed);
    assert_eq!(first.0.len(), 1);
    assert_eq!(first.1, 50);
}

#[test]
fn counter_writes_cannot_make_a_prepaid_order_unfunded() {
    let (queue, balance) = run(150, -75, ("Debit", "Other"));
    assert!(queue.is_empty());
    assert_eq!(balance, 75);
    let (queue, balance) = run(50, 75, ("Credit", "Other"));
    assert!(queue.is_empty());
    assert_eq!(balance, 125);
}

#[test]
fn an_exhausted_admission_guard_rejects_the_whole_spawn_bucket() {
    let guards = std::iter::repeat_n("Cond_Always", 2048)
        .collect::<Vec<_>>()
        .join(",");
    let requests = std::iter::repeat_n("Eff_EnqueueAbility(Self,Build)", 40)
        .collect::<Vec<_>>()
        .join(",");
    let ini = format!(
        "\
        [Tag:Changed]\n[Entity:Factory]\nAbilities=Build\nEvents=Spawn\n[Entity:Child]\n\
        [QueueManager:Queue]\nMode=SingleThread\nCapacity=8\nExitOffsets=Offset(1,0)\n\
        [Ability:Build]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=1\n\
        ProduceEntity=Child\nStartCondition={guards}\n\
        [Event:Spawn]\nEvent=OnSpawn\nEffect=Eff_SetTag(Self,Changed,yes),{requests}\n"
    );
    let compiled = compile_ini("enqueue-budget.ini", &ini).unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let changed = compiled.symbols.tag("Changed").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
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
        template: factory,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == engine_sim::DiagnosticKind::EffectWorkLimit)
    );
    assert!(!sim.has_tag(ScopeTarget::Entity(entity), changed));
    assert!(sim.production_queue(entity).is_empty());
}
