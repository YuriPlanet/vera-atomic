// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{coord, spawn};
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Sim};
use std::sync::Arc;

#[test]
fn curved_motion_samples_the_current_ramp_every_frame() {
    let rules = compile_ini("curve.ini", "[Pathfinding]\nPathSmoothing=Octile\nCornerMode=Strict\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.125\nCornerArc=CellArc\n[Entity:Tank]\nLocomotor=T\n").unwrap().rules;
    let map = StaticMap::from_cells(
        (0..8)
            .flat_map(|y| {
                (0..8).map(move |x| {
                    (
                        coord(x, y),
                        TerrainCell {
                            height: 0,
                            ramp: 1,
                            blocked: (x, y) == (1, 0),
                            edges: 15,
                            land_type: 0,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_new_on_map(
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let unit = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target: coord(2, 0),
        append: false,
    }])
    .unwrap();
    let mut arc_seen = false;
    for _ in 0..200 {
        let pose = sim.spatial_pose(unit).unwrap();
        let local = |bits: i64| bits.rem_euclid(1_i64 << 32);
        let expected = engine_map::sample_ramp(
            0,
            1,
            local(pose.position.x.to_bits()),
            local(pose.position.y.to_bits()),
            engine_math::TERRAIN_LEVEL_Q32,
        )
        .unwrap()
        .height;
        assert_eq!(pose.z.to_bits(), expected);
        arc_seen |= sim.debug_movement(unit).unwrap().arc.is_some();
        if sim.movement_status(unit).unwrap().ready {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(arc_seen);
    assert_eq!(sim.position(unit).unwrap().cell_floor(), coord(2, 0));
}

#[test]
fn cell_arc_samples_the_current_ramp_every_frame() {
    let rules = compile_ini("cell-curve.ini", "[Pathfinding]\nPathSmoothing=Octile\nCornerMode=Strict\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.125\nTurnSpeed=0.0625\nCornerArc=CellArc\n[Entity:Tank]\nLocomotor=T\n").unwrap().rules;
    let map = StaticMap::from_cells(
        (0..6)
            .flat_map(|y| {
                (0..7).map(move |x| {
                    (
                        coord(x, y),
                        TerrainCell {
                            height: 0,
                            ramp: 1,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_new_on_map(
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap();
    sim.step(&[spawn(0, 1, 0)]).unwrap();
    let unit = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target: coord(4, 3),
        append: false,
    }])
    .unwrap();
    let mut arc_seen = false;
    for _ in 0..200 {
        let pose = sim.spatial_pose(unit).unwrap();
        let local = |bits: i64| bits.rem_euclid(1_i64 << 32);
        let expected = engine_map::sample_ramp(
            0,
            1,
            local(pose.position.x.to_bits()),
            local(pose.position.y.to_bits()),
            engine_math::TERRAIN_LEVEL_Q32,
        )
        .unwrap()
        .height;
        assert_eq!(pose.z.to_bits(), expected);
        arc_seen |= sim.debug_movement(unit).unwrap().arc.is_some_and(|arc| {
            arc.start.cell_floor() == arc.control.cell_floor()
                && arc.end.cell_floor() == arc.control.cell_floor()
        });
        if sim.movement_status(unit).unwrap().ready {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(arc_seen, "the cell-arc execution path must be exercised");
    assert_eq!(sim.position(unit).unwrap().cell_floor(), coord(4, 3));
}
