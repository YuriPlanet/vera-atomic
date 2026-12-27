// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_net::{Recorder, ReplayError};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

#[test]
fn in_flight_shot_replays_after_source_despawn_and_diverges_at_edited_frame() {
    let compiled = compile_ini(
        "golden.ini",
        include_str!("../../../engine-schema/tests/fixtures/rule_compiler/01_weapons.ini"),
    )
    .unwrap();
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
    let position = |x: i32| Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits(1_i64 << 31),
    };
    let setup = vec![
        Command::Spawn {
            template: compiled.symbols.template("HTNK_EX").unwrap(),
            house: HouseId(0),
            position: position(0),
        },
        Command::Spawn {
            template: compiled.symbols.template("GroundTarget").unwrap(),
            house: HouseId(1),
            position: position(3),
        },
    ];
    let mut sim =
        Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), Arc::clone(&map)).unwrap();
    sim.step(&setup).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let mut recorder = Recorder::new(&compiled.rules, Arc::clone(&map), houses, setup).unwrap();
    recorder
        .step(&mut sim, &[Command::Despawn { entity: ids[0] }])
        .unwrap();
    for _ in 0..3 {
        recorder.step(&mut sim, &[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), Some((380, 500)));
    let mut replay = recorder.finish().unwrap();
    assert_eq!(
        replay
            .verify_on_map(compiled.rules.clone(), Arc::clone(&map))
            .unwrap()
            .len(),
        4
    );
    replay.frame_commands_mut(0).unwrap().clear();
    assert!(matches!(
        replay.verify_on_map(compiled.rules, map),
        Err(ReplayError::Diverged { frame: 1, .. })
    ));
}
