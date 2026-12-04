// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;
use std::sync::Arc;

#[test]
fn controlled_flight_integrates_and_starts_orders_from_committed_pose() {
    let compiled = compile_ini(
        "air-pose.ini",
        "\
[Locomotor:Air]\nMode=Flight\nSpeed=0.5\nMinSpeed=0\nPreferredHeight=2\nLiftRate=0.5\n\
[Entity:Plane]\nComponents=Transform,CommandQueue\nLocomotor=Air\n",
    )
    .unwrap();
    let plane = compiled.symbols.template("Plane").unwrap();
    let map = StaticMap::from_cells(
        (0..8)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap();
    let center = |x| Position::at_cell_center(CellCoord { x, y: 0 });
    sim.step(&[Command::Spawn {
        template: plane,
        house: HouseId(0),
        position: center(1),
    }])
    .unwrap();
    let id = sim.entities().next().unwrap();
    let handle = sim.registry.get(id).unwrap();
    let original = sim.spatial_pose(id).unwrap();
    let relocated = SpatialPose {
        position: center(4),
        ..original
    };
    sim.commit_spatial_pose(handle, relocated);
    sim.step(&[]).unwrap();
    assert_eq!(sim.spatial_pose(id), Some(relocated));
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: CellCoord { x: 6, y: 0 },
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.entities.air_flights.get(handle.slot).unwrap().holding,
        CellCoord { x: 4, y: 0 }
    );
    assert!(sim.position(id).unwrap().x > relocated.position.x);
    assert_eq!(sim.spatial_pose(id).unwrap().z, relocated.z);
}
