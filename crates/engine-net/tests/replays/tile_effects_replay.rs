// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_net::{Recorder, ReplayError};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;
#[test]
fn tile_refresh_replays_and_a_changed_refresh_diverges_at_the_changed_frame() {
    let c = compile_ini(
        "tile.ini",
        include_str!("../../../engine-sim/tests/fixtures/tile-effects.ini"),
    )
    .unwrap();
    let world = Arc::new(
        StaticMap::from_cells(
            (0..8)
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
                .collect(),
        )
        .unwrap(),
    );
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let setup = vec![Command::Spawn {
        template: c.symbols.template("Emitter").unwrap(),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((3i64 << 32) + (1 << 31)),
            y: SimFixed::from_bits((3i64 << 32) + (1 << 31)),
        },
    }];
    let mut sim = Sim::try_new_on_map(c.rules.clone(), houses.clone(), Arc::clone(&world)).unwrap();
    sim.step(&setup).unwrap();
    let id = sim.entities().next().unwrap();
    let counter = c.symbols.counter("Refresh").unwrap();
    let mut record = Recorder::new(&c.rules, Arc::clone(&world), houses, setup).unwrap();
    for frame in 1..=8 {
        let commands = if frame == 3 {
            vec![Command::AddCounter {
                target: ScopeTarget::Entity(id),
                counter,
                delta: 1,
            }]
        } else {
            vec![]
        };
        record.step(&mut sim, &commands).unwrap();
    }
    let mut replay = record.finish().unwrap();
    assert_eq!(
        replay
            .verify_on_map(c.rules.clone(), Arc::clone(&world))
            .unwrap()
            .len(),
        8
    );
    replay.frame_commands_mut(2).unwrap().clear();
    assert!(matches!(
        replay.verify_on_map(c.rules, world),
        Err(ReplayError::Diverged { frame: 3, .. })
    ));
}
