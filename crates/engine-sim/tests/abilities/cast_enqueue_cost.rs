// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{AbilityDiagnosticKind, Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn run(initial: i64, sequence: bool) -> (i64, usize, bool, bool) {
    let effect = if sequence {
        "Chain"
    } else {
        "Eff_EnqueueAbility(Self,Build)"
    };
    let ini = format!(
        "\
[Counter:Money]
Scope=House
Min=0
Max=200
Initial={initial}
[Entity:Factory]
Abilities=Cast,Build
[Entity:Unit]
[QueueManager:Q]
Mode=SingleThread
Capacity=1
ExitOffsets=Offset(1,0)
[Ability:Build]
TriggerMode=Active
QueueManager=Q
ChargeTime=10
ProduceEntity=Unit
CostMode=Prepay
Cost=Money(60)
[Ability:Cast]
TriggerMode=Active
CostMode=PayOnCast
Cost=Money(60)
Cooldown=20
Effects={effect}
[Effect:Chain]
Sequence=Queue
[Effect:Queue]
Op=Eff_EnqueueAbility(Self,Build)
"
    );
    let compiled = compile_ini("cast-enqueue-cost.ini", &ini).unwrap();
    let template = compiled.symbols.template("Factory").unwrap();
    let ability = compiled.symbols.ability("Cast").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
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
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template,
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
        caster: factory,
        ability,
    }])
    .unwrap();
    (
        sim.counter(ScopeTarget::House(HouseId(0)), money).unwrap(),
        sim.production_queue(factory).len(),
        sim.ability_cooldown_until(factory, ability).is_some(),
        sim.ability_diagnostics()
            .iter()
            .any(|d| d.kind == AbilityDiagnosticKind::NoEffect),
    )
}

#[test]
fn pay_on_cast_requires_enough_funds_for_both_cast_and_queued_order() {
    for sequence in [false, true] {
        assert_eq!(run(100, sequence), (100, 0, false, true));
        assert_eq!(run(120, sequence), (0, 1, true, false));
    }
}
