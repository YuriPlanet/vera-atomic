// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, CounterId, QueueManagerId, TemplateId, compile_ini};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, OperationId, Position, ScopeTarget, Sim};
use std::sync::Arc;

struct Case {
    sim: Sim,
    factory: TemplateId,
    child: TemplateId,
    ability: AbilityId,
    money: CounterId,
    manager: QueueManagerId,
}
fn setup(mode: &str, concurrency: &str) -> Case {
    let ini = format!(
        "[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
        [Entity:Factory]\nAbilities=Build\n[Entity:Child]\n\
        [QueueManager:Queue]\nScope=House\nMode={mode}\n{concurrency}\nCapacity=4\nExitOffsets=Offset(1,0)\n\
        [Ability:Build]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=4\nProduceEntity=Child\nCostMode=Prepay\nCost=Money(10)\n"
    );
    let c = compile_ini("house-production.ini", &ini).unwrap();
    let factory = c.symbols.template("Factory").unwrap();
    let child = c.symbols.template("Child").unwrap();
    let ability = c.symbols.ability("Build").unwrap();
    let money = c.symbols.counter("Money").unwrap();
    let manager = c.rules.abilities[ability.0 as usize].queue_manager.unwrap();
    let cells = (0..12)
        .flat_map(|y| {
            (0..12).map(move |x| {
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
        .collect();
    let sim = Sim::try_new_on_map(
        c.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    Case {
        sim,
        factory,
        child,
        ability,
        money,
        manager,
    }
}

#[test]
fn house_orders_remain_queryable_and_cancellable_after_last_factory_loss() {
    let mut c = setup("SingleThread", "");
    c.sim.step(&[spawn(c.factory, 0, 2, 2)]).unwrap();
    let factory = c.sim.entities().next().unwrap();
    c.sim
        .step(&[request(c.ability, factory), request(c.ability, factory)])
        .unwrap();
    let orders = c.sim.house_production_queue(HouseId(0), c.manager);
    assert_eq!(orders.len(), 2);
    c.sim.step(&[Command::Despawn { entity: factory }]).unwrap();
    let view_key = engine_sim::UiQueueRef::House { manager: c.manager };
    let hash = c.sim.state_hash();
    let view = c.sim.observe_production(HouseId(0), view_key).unwrap();
    assert_eq!(view.orders.len(), 2);
    assert_eq!(view.orders[0].phase, engine_sim::UiProductionPhase::Paused);
    assert_eq!(view.orders[0].assigned, Some(false));
    assert_eq!(view.orders[0].progress.unwrap().whole, 1);
    assert!(
        c.sim
            .observe_production(HouseId(1), view_key)
            .unwrap()
            .orders
            .is_empty()
    );
    assert_eq!(
        c.sim
            .observe_production_bounded(HouseId(0), view_key, &mut 1),
        Err(engine_sim::UiObservationError::BudgetExceeded)
    );
    assert_eq!(hash, c.sim.state_hash());
    assert_eq!(
        c.sim
            .house_production_order(HouseId(0), c.manager, orders[0].id)
            .unwrap()
            .due_frame,
        None
    );
    let cancel = |house, id| Command::CancelOperation {
        house: HouseId(house),
        operation: OperationId::HouseProduction {
            manager: c.manager,
            order: id,
        },
    };
    c.sim
        .step(&[
            cancel(1, orders[0].id),
            cancel(0, orders[0].id),
            cancel(0, orders[0].id),
        ])
        .unwrap();
    assert_eq!(balance(&c, 0), 90);
    assert_eq!(balance(&c, 1), 100);
    assert!(
        c.sim
            .house_production_order(HouseId(0), c.manager, orders[0].id)
            .is_none()
    );
    assert_eq!(c.sim.house_production_queue(HouseId(0), c.manager).len(), 1);
    assert_eq!(c.sim.production_work().pending_orders, 1);
    c.sim.step(&[spawn(c.factory, 0, 5, 5)]).unwrap();
    let replacement = c
        .sim
        .entities()
        .find(|&e| c.sim.template(e) == Some(c.factory))
        .unwrap();
    c.sim
        .step(&[
            request(c.ability, replacement),
            request(c.ability, replacement),
            request(c.ability, replacement),
        ])
        .unwrap();
    assert_eq!(c.sim.production_queue(replacement).len(), 4);
    assert_eq!(balance(&c, 0), 60);
    for _ in 0..4 {
        c.sim.step(&[]).unwrap();
    }
    assert!(c.sim.entities().any(|e| c.sim.template(e) == Some(c.child)));
}

#[test]
fn production_admission_observes_each_factory_condition_without_mutating_state() {
    let ini = "[Counter:Gate]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
        [Counter:Money]\nScope=House\nMin=0\nMax=10\nInitial=10\n\
        [Entity:Factory]\nAbilities=Build\nCounters=Gate\n[Entity:Child]\n\
        [QueueManager:Q]\nScope=House\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
        [Ability:Build]\nTriggerMode=Active\nStartCondition=Cond_CounterGTE(Self,Gate,1)\n\
        QueueManager=Q\nChargeTime=100\nProduceEntity=Child\nCostMode=Prepay\nCost=Money(10)\n";
    let compiled = compile_ini("per-factory-admission.ini", ini).unwrap();
    let template = compiled.symbols.template("Factory").unwrap();
    let ability = compiled.symbols.ability("Build").unwrap();
    let gate = compiled.symbols.counter("Gate").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let cells = (0..8)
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
        .collect();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    sim.step(&[
        spawn(template, 0, 0, 0),
        spawn(template, 0, 2, 0),
        spawn(template, 1, 4, 0),
    ])
    .unwrap();
    let factories: Vec<_> = sim.entities().collect();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(factories[1]),
        counter: gate,
        delta: 1,
    }])
    .unwrap();
    let hash = sim.state_hash();
    let mut budget = 20;
    assert_eq!(
        sim.observe_production_admission(HouseId(0), factories[0], ability, &mut budget),
        Ok(false)
    );
    assert_eq!(
        sim.observe_production_admission(HouseId(0), factories[1], ability, &mut budget),
        Ok(true)
    );
    assert_eq!(budget, 18);
    assert_eq!(
        sim.observe_production_admission(HouseId(0), factories[1], ability, &mut 0),
        Err(engine_sim::UiObservationError::BudgetExceeded)
    );
    assert_eq!(
        sim.observe_production_admission(HouseId(1), factories[1], ability, &mut budget),
        Err(engine_sim::UiObservationError::NotOwner)
    );
    assert_eq!(
        sim.observe_production_admission(HouseId(2), factories[1], ability, &mut budget),
        Err(engine_sim::UiObservationError::InvalidHouse)
    );
    assert_eq!(
        sim.observe_production_admission(
            HouseId(0),
            factories[1],
            AbilityId(u32::MAX),
            &mut budget
        ),
        Err(engine_sim::UiObservationError::InvalidReference)
    );
    assert_eq!(sim.state_hash(), hash);
    assert!(sim.production_diagnostics().is_empty());
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: money,
        delta: -10,
    }])
    .unwrap();
    assert_eq!(
        sim.observe_production_admission(HouseId(0), factories[1], ability, &mut 0),
        Ok(false)
    );
    sim.step(&[
        Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: money,
            delta: 10,
        },
        request(ability, factories[1]),
    ])
    .unwrap();
    assert_eq!(sim.production_queue(factories[1]).len(), 1);
    assert_eq!(
        sim.observe_production_admission(HouseId(0), factories[1], ability, &mut 0),
        Ok(false)
    );
    sim.step(&[
        Command::Despawn {
            entity: factories[2],
        },
        spawn(template, 1, 4, 0),
    ])
    .unwrap();
    assert_eq!(
        sim.observe_production_admission(HouseId(1), factories[2], ability, &mut budget),
        Err(engine_sim::UiObservationError::InvalidEntity)
    );
}
fn spawn(template: TemplateId, house: u32, x: i32, y: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
        },
    }
}
fn request(ability: AbilityId, factory: EntityId) -> Command {
    Command::RequestAbility {
        house: HouseId(0),
        caster: factory,
        ability,
    }
}
fn balance(case: &Case, house: u32) -> i64 {
    case.sim
        .counter(ScopeTarget::House(HouseId(house)), case.money)
        .unwrap()
}

#[test]
fn lost_primary_uses_a_live_house_factory_and_preserves_escrow() {
    for (mode, concurrency) in [
        ("SingleThread", ""),
        ("MultiThread_Parallel", "Concurrency=2"),
    ] {
        let mut c = setup(mode, concurrency);
        c.sim
            .step(&[
                spawn(c.factory, 0, 2, 2),
                spawn(c.factory, 0, 7, 7),
                spawn(c.factory, 1, 2, 8),
            ])
            .unwrap();
        let factories: Vec<_> = c.sim.entities().collect();
        let (primary, fallback, foreign) = (factories[0], factories[1], factories[2]);
        c.sim.step(&[request(c.ability, primary)]).unwrap();
        assert_eq!(c.sim.production_queue(fallback).len(), 1);
        assert!(c.sim.production_queue(foreign).is_empty());
        c.sim.step(&[Command::Despawn { entity: primary }]).unwrap();
        assert_eq!(balance(&c, 0), 90);
        assert_eq!(balance(&c, 1), 100);
        for _ in 0..7 {
            c.sim.step(&[]).unwrap();
        }
        let child = c
            .sim
            .entities()
            .find(|&e| c.sim.template(e) == Some(c.child))
            .unwrap();
        assert_eq!(
            c.sim.position(child).unwrap().cell_floor(),
            CellCoord { x: 8, y: 7 }
        );
        assert!(c.sim.production_queue(fallback).is_empty());
    }
}

#[test]
fn no_factory_pauses_without_polling_then_resumes_when_one_appears() {
    let mut c = setup("SingleThread", "");
    c.sim.step(&[spawn(c.factory, 0, 2, 2)]).unwrap();
    let factory = c.sim.entities().next().unwrap();
    c.sim.step(&[request(c.ability, factory)]).unwrap();
    c.sim.step(&[Command::Despawn { entity: factory }]).unwrap();
    assert_eq!(balance(&c, 0), 90);
    for _ in 0..8 {
        c.sim.step(&[]).unwrap();
        assert_eq!(c.sim.production_work().attempts, 0);
    }
    c.sim.step(&[spawn(c.factory, 0, 5, 5)]).unwrap();
    let replacement = c
        .sim
        .entities()
        .find(|&e| c.sim.template(e) == Some(c.factory))
        .unwrap();
    assert_eq!(c.sim.production_queue(replacement).len(), 1);
    for _ in 0..7 {
        c.sim.step(&[]).unwrap();
    }
    assert!(c.sim.entities().any(|e| c.sim.template(e) == Some(c.child)));
    assert_eq!(balance(&c, 0), 90);
}

#[test]
fn parallel_orders_use_their_own_factory_speed_and_resume_independently() {
    let ini = "[Counter:Speed]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
        [Entity:FastFactory]\nAbilities=BuildA\nCounters=Speed\nEvents=Accelerate\n\
        [Entity:SlowFactory]\nAbilities=BuildB\n[Entity:UnitA]\n[Entity:UnitB]\n\
        [Event:Accelerate]\nEvent=OnCounterChanged(Speed)\nEffect=Eff_SetModifier(Self,Self,BuildSpeed,2)\n\
        [QueueManager:Q]\nScope=House\nMode=MultiThread_Parallel\nConcurrency=2\nCapacity=4\nExitOffsets=Offset(1,0)\n\
        [Ability:BuildA]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=10\nProduceEntity=UnitA\n\
        [Ability:BuildB]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=10\nProduceEntity=UnitB\n";
    let c = compile_ini("house-speeds.ini", ini).unwrap();
    let fast_type = c.symbols.template("FastFactory").unwrap();
    let slow_type = c.symbols.template("SlowFactory").unwrap();
    let unit_a = c.symbols.template("UnitA").unwrap();
    let unit_b = c.symbols.template("UnitB").unwrap();
    let a = c.symbols.ability("BuildA").unwrap();
    let b = c.symbols.ability("BuildB").unwrap();
    let speed = c.symbols.counter("Speed").unwrap();
    let cells = (0..12)
        .flat_map(|y| {
            (0..12).map(move |x| {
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
        .collect();
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    sim.step(&[spawn(fast_type, 0, 2, 2), spawn(slow_type, 0, 7, 7)])
        .unwrap();
    let fast = sim
        .entities()
        .find(|&e| sim.template(e) == Some(fast_type))
        .unwrap();
    let slow = sim
        .entities()
        .find(|&e| sim.template(e) == Some(slow_type))
        .unwrap();
    sim.step(&[
        request(a, fast),
        request(b, slow),
        Command::AddCounter {
            target: ScopeTarget::Entity(fast),
            counter: speed,
            delta: 1,
        },
    ])
    .unwrap();
    let queue = sim.production_queue(fast);
    assert!(queue[0].due_frame.unwrap() < queue[1].due_frame.unwrap());
    sim.step(&[Command::Despawn { entity: slow }]).unwrap();
    let queue = sim.production_queue(fast);
    assert!(queue[0].due_frame.is_some());
    assert_eq!(queue[1].due_frame, None);
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.entities().any(|e| sim.template(e) == Some(unit_a)));
    assert!(!sim.entities().any(|e| sim.template(e) == Some(unit_b)));
    sim.step(&[spawn(slow_type, 0, 7, 7)]).unwrap();
    let resumed = sim.production_queue(fast)[0].due_frame.unwrap();
    assert!(resumed - sim.frame() < 10);
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.entities().any(|e| sim.template(e) == Some(unit_b)));
}
