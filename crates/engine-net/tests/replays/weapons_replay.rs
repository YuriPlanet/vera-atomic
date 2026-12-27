// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_net::{Recorder, ReplayError};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

#[test]
fn automatic_fire_replays_and_alliance_change_diverges_at_the_changed_frame() {
    let c = compile_ini(
        "auto-weapons.ini",
        include_str!("../../../engine-sim/tests/fixtures/auto-weapons.ini"),
    )
    .unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..12)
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
            side: 1,
            alliance: 1,
        },
    ];
    let position = |x: i32| Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((2i64 << 32) + (1 << 31)),
    };
    let setup = vec![
        Command::Spawn {
            template: c.symbols.template("Shooter").unwrap(),
            house: HouseId(0),
            position: position(2),
        },
        Command::Spawn {
            template: c.symbols.template("GroundUnit").unwrap(),
            house: HouseId(1),
            position: position(4),
        },
    ];
    let mut sim = Sim::try_new_on_map(c.rules.clone(), houses.clone(), Arc::clone(&map)).unwrap();
    sim.step(&setup).unwrap();
    let target = sim.entities().nth(1).unwrap();
    assert_eq!(sim.health(target), Some((80, 100)));
    let mut recorder = Recorder::new(&c.rules, Arc::clone(&map), houses, setup).unwrap();
    for _ in 0..4 {
        recorder.step(&mut sim, &[]).unwrap();
    }
    assert_eq!(sim.health(target), Some((40, 100)));
    let mut replay = recorder.finish().unwrap();
    assert_eq!(
        replay
            .verify_on_map(c.rules.clone(), Arc::clone(&map))
            .unwrap()
            .len(),
        4
    );
    replay
        .frame_commands_mut(1)
        .unwrap()
        .push(Command::SetAlliance {
            house: HouseId(1),
            alliance: 0,
        });
    assert!(matches!(
        replay.verify_on_map(c.rules, map),
        Err(ReplayError::Diverged { frame: 2, .. })
    ));
}
