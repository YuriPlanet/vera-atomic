// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn run(profile: &str, frames: usize) -> Vec<i64> {
    let ini = format!(
        "\
[Counter:Timeouts]\nScope=Global\nMin=0\nMax=100\nInitial=0\n\
[Locomotor:Air]\nMode=Flight\nSpeedPerTick=0.5\nPreferredHeight=2\n{profile}\n\
[Event:Timeout]\nEvent=OnMotionTimeout\nEffect=Eff_AddCounter(Global,Timeouts,1)\n\
[Event:Landed]\nEvent=OnLanded\nEffect=Eff_AddCounter(Global,Timeouts,10)\n\
[Entity:Plane]\nLocomotor=Air\nEvents=Timeout,Landed\n"
    );
    let compiled = compile_ini("lifetime.ini", &ini).unwrap();
    let plane = compiled.symbols.template("Plane").unwrap();
    let counter = compiled.symbols.counter("Timeouts").unwrap();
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
    let position = Position {
        x: SimFixed::from_bits(1_i64 << 31),
        y: SimFixed::from_bits(1_i64 << 31),
    };
    sim.step(&[Command::Spawn {
        template: plane,
        house: HouseId(0),
        position,
    }])
    .unwrap();
    let mut values = vec![sim.counter(ScopeTarget::Global, counter).unwrap()];
    for _ in 1..frames {
        sim.step(&[]).unwrap();
        values.push(sim.counter(ScopeTarget::Global, counter).unwrap());
    }
    values
}

#[test]
fn controlled_flight_timeout_fires_once_at_fifteen_frames() {
    let values = run("LiftRate=0.5\nLifetime=15", 18);
    assert!(values[..14].iter().all(|&value| value == 0), "{values:?}");
    assert_eq!(&values[14..], &[1, 1, 1, 1]);
}

#[test]
fn controlled_flight_timeout_continues_when_map_boundary_holds_motion() {
    let values = run("LiftRate=0.5\nMinSpeedPerTick=0.25\nLifetime=15", 18);
    assert!(values[..14].iter().all(|&value| value == 0), "{values:?}");
    assert_eq!(&values[14..], &[1, 1, 1, 1]);
}

#[test]
fn default_flight_remains_active_past_ballistic_default() {
    assert!(run("LiftRate=0.5", 3605).iter().all(|&value| value == 0));
}

#[test]
fn controlled_landing_and_timeout_are_both_delivered_on_expiry_frame() {
    let values = run(
        "LiftRate=0\nGravity=1\nLifetime=2\nGroundContact=LandToGrid",
        3,
    );
    assert_eq!(values, [0, 11, 11]);
}
