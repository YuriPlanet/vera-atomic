// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, Sim};
use std::sync::Arc;

fn scenario() -> Sim {
    let ini = "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=7,2\nHeight=2\nLandType=Clear\n[Locomotor:Ground]\nMode=GroundTrack\nSpeed=1\n[Entity:Unit]\nLocomotor=Ground\n";
    let compiled = compile_ini("formation-surfaces.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                height: 0,
                                edges: 15,
                                land_type: 0,
                                blocked: false,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let spawns = [0, 7]
        .into_iter()
        .flat_map(|surface_id| {
            (1..=2).map(move |x| InitialEntitySpawn {
                cell: CellCoord { x, y: 1 },
                template,
                house: HouseId(0),
                surface_id,
                facing: 0,
                health_override: None,
            })
        })
        .collect();
    Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &InitialScene {
            spawns,
            ..InitialScene::default()
        },
        &[],
    )
    .unwrap()
}

#[test]
fn same_xy_formations_keep_each_surface_and_relative_spacing() {
    let mut sim = scenario();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: ids.clone(),
        target: CellCoord { x: 4, y: 1 },
        append: false,
    }])
    .unwrap();
    for _ in 0..80 {
        sim.step(&[]).unwrap();
    }
    for (index, &id) in ids.iter().enumerate() {
        assert_eq!(
            sim.position(id).unwrap().cell_floor(),
            CellCoord {
                x: 4 + (index % 2) as i32,
                y: 1
            }
        );
        assert_eq!(
            sim.spatial_pose(id).unwrap().surface_id,
            if index < 2 { 0 } else { 7 }
        );
    }
}

#[test]
fn invalid_member_rejects_whole_multi_surface_order() {
    let mut sim = scenario();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Despawn { entity: ids[3] }]).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: ids.clone(),
        target: CellCoord { x: 4, y: 1 },
        append: false,
    }])
    .unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    for (index, &id) in ids[..3].iter().enumerate() {
        assert_eq!(
            sim.position(id).unwrap().cell_floor(),
            CellCoord {
                x: 1 + (index % 2) as i32,
                y: 1
            }
        );
    }
}

#[test]
fn disconnected_deck_members_get_reachable_adjacent_cells() {
    let ini = "[SurfaceSpan:Left]\nSurfaceId=7\nFrom=0,0\nTo=2,0\nHeight=2\nLandType=Clear\n[SurfaceSpan:Right]\nSurfaceId=7\nFrom=4,0\nTo=6,0\nHeight=2\nLandType=Clear\n[Locomotor:Ground]\nMode=GroundTrack\nSpeed=1\n[Entity:Unit]\nLocomotor=Ground\n";
    let compiled = compile_ini("formation-disconnected.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..7)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            height: 0,
                            edges: 15,
                            land_type: 0,
                            blocked: false,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let spawns = [1, 5]
        .into_iter()
        .map(|x| InitialEntitySpawn {
            cell: CellCoord { x, y: 0 },
            template,
            house: HouseId(0),
            surface_id: 7,
            facing: 0,
            health_override: None,
        })
        .collect();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &InitialScene {
            spawns,
            ..InitialScene::default()
        },
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: ids.clone(),
        target: CellCoord { x: 3, y: 0 },
        append: false,
    }])
    .unwrap();
    for _ in 0..40 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(ids[0]).unwrap().cell_floor(),
        CellCoord { x: 2, y: 0 }
    );
    assert_eq!(
        sim.position(ids[1]).unwrap().cell_floor(),
        CellCoord { x: 4, y: 0 }
    );
}
