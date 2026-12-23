// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    AbilityDiagnosticKind, Command, HouseId, HouseSetup, OperationId, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

const RULES: &str = "
[Counter:Power]
Scope=House
Min=0
Max=10
Initial=0
[Counter:Result]
Scope=House
Min=0
Max=10
Initial=0
[Entity:Caster]
Abilities=Pulse
[Ability:Pulse]
TriggerMode=Active
StartCondition=Cond_ValueGTE(Counter(OwnerHouse,Power),1)
ChargeTime=3
Effects=Eff_AddCounter(OwnerHouse,Result,1)
";

#[test]
fn active_start_condition_and_hold_preserve_house_isolation() {
    let compiled = compile_ini("m4c-active.ini", RULES).unwrap();
    let caster_type = compiled.symbols.template("Caster").unwrap();
    let ability = compiled.symbols.ability("Pulse").unwrap();
    let power = compiled.symbols.counter("Power").unwrap();
    let result = compiled.symbols.counter("Result").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..2)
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
    let position = |x: i64| Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    };
    sim.step(&[
        Command::Spawn {
            template: caster_type,
            house: HouseId(0),
            position: position(0),
        },
        Command::Spawn {
            template: caster_type,
            house: HouseId(1),
            position: position(1),
        },
    ])
    .unwrap();
    let entities: Vec<_> = sim.entities().collect();
    let request = |house, caster: engine_sim::EntityId| Command::RequestAbility {
        house: HouseId(house),
        caster: caster.into(),
        ability,
    };
    sim.step(&[request(0, entities[0])]).unwrap();
    assert!(sim.cast_sessions(entities[0]).into_iter().next().is_none());
    assert!(
        sim.ability_diagnostics()
            .iter()
            .any(|d| d.kind == AbilityDiagnosticKind::StartCondition)
    );
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: power,
        delta: 1,
    }])
    .unwrap();
    sim.step(&[request(0, entities[0]), request(1, entities[1])])
        .unwrap();
    assert!(sim.cast_sessions(entities[1]).into_iter().next().is_none());
    let cast = sim
        .cast_sessions(entities[0])
        .into_iter()
        .next()
        .unwrap()
        .id;
    let operation = OperationId::Cast {
        caster: entities[0].into(),
        cast,
    };
    sim.step(&[Command::SetOperationHold {
        house: HouseId(0),
        operation,
        held: true,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.cast_sessions(entities[0]).into_iter().next().is_some());
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), result), Some(0));
    sim.step(&[Command::SetOperationHold {
        house: HouseId(0),
        operation,
        held: false,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), result), Some(1));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(1)), result), Some(0));
}
