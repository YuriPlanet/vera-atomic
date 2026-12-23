// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim, UiQueueRef};

const RULES: &str = r#"
[Tag:Done]
[Counter:Money]
Scope=House
Min=0
Max=100
Initial=10
[Entity:Caster]
Abilities=Cast
[Entity:Factory]
Abilities=Build
[Entity:Unit]
[QueueManager:Q]
Scope=Entity
Capacity=1
ExitOffsets=Offset(1,0),Offset(0,1)
[Ability:Cast]
TriggerMode=Active
ChargeTime=4
CostMode=DuringCharge
Cost=Money(40)
Effects=Eff_SetTag(Self,Done,yes)
[Ability:Build]
TriggerMode=Active
QueueManager=Q
ChargeTime=4
CostMode=DuringCharge
Cost=Money(40)
ProduceEntity=Unit
"#;

fn position(x: i32, y: i32) -> Position {
    let axis = |v: i32| SimFixed::from_bits((i64::from(v) << 32) + (1_i64 << 31));
    Position {
        x: axis(x),
        y: axis(y),
    }
}

#[test]
fn queued_and_direct_installments_compete_and_retry_in_phase_order() {
    let compiled = compile_ini("operation-installments.ini", RULES).unwrap();
    let caster_type = compiled.symbols.template("Caster").unwrap();
    let factory_type = compiled.symbols.template("Factory").unwrap();
    let unit_type = compiled.symbols.template("Unit").unwrap();
    let cast = compiled.symbols.ability("Cast").unwrap();
    let build = compiled.symbols.ability("Build").unwrap();
    let manager = compiled.rules.abilities[build.0 as usize]
        .queue_manager
        .unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let done = compiled.symbols.tag("Done").unwrap();
    let cells = (0..8)
        .flat_map(|y| {
            (0..8).map(move |x| {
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
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    let house = HouseId(0);
    let account = ScopeTarget::House(house);
    sim.step(&[
        Command::Spawn {
            template: caster_type,
            house,
            position: position(1, 1),
        },
        Command::Spawn {
            template: factory_type,
            house,
            position: position(4, 4),
        },
    ])
    .unwrap();
    let caster = sim
        .entities()
        .find(|&id| sim.template(id) == Some(caster_type))
        .unwrap();
    let factory = sim
        .entities()
        .find(|&id| sim.template(id) == Some(factory_type))
        .unwrap();
    let queue = UiQueueRef::Entity {
        entity: factory,
        manager,
    };
    sim.step(&[
        Command::RequestAbility {
            house,
            caster: caster.into(),
            ability: cast,
        },
        Command::RequestAbility {
            house,
            caster: factory.into(),
            ability: build,
        },
    ])
    .unwrap();
    sim.step(&[]).unwrap();
    let order = sim.observe_production(house, queue).unwrap().orders[0];
    assert_eq!(
        (
            sim.counter(account, money),
            order.progress.unwrap().whole,
            order.waiting_for_funds
        ),
        (Some(0), 1, false)
    );
    let session = sim.cast_sessions(caster).into_iter().next().unwrap();
    assert_eq!((session.charged_frames, session.paid), (0, 0));

    // The command credits before both schedulers. Production runs first and
    // consumes this installment, so the direct cast remains blocked.
    sim.step(&[Command::AddCounter {
        target: account,
        counter: money,
        delta: 10,
    }])
    .unwrap();
    let order = sim.observe_production(house, queue).unwrap().orders[0];
    assert_eq!(
        (sim.counter(account, money), order.progress.unwrap().whole),
        (Some(0), 2)
    );
    let session = sim.cast_sessions(caster).into_iter().next().unwrap();
    assert_eq!((session.charged_frames, session.paid), (0, 0));

    sim.step(&[Command::AddCounter {
        target: account,
        counter: money,
        delta: 60,
    }])
    .unwrap();
    let session = sim.cast_sessions(caster).into_iter().next().unwrap();
    assert_eq!((session.charged_frames, session.paid), (1, 10));
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(account, money), Some(0));
    assert!(sim.has_tag(ScopeTarget::Entity(caster), done));
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == Some(unit_type))
            .count(),
        1
    );
    assert!(
        sim.observe_production(house, queue)
            .unwrap()
            .orders
            .is_empty()
    );
}
