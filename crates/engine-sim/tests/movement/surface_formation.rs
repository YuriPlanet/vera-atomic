// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, Sim};
use std::sync::Arc;

fn scenario() -> Sim {
    let ini = "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=7,2\nHeight=2\nLandType=Clear\n[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Ground\n";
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
                                ramp: 0,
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
fn dispersed_deck_units_follow_the_gather_policy() {
    let ini = "[Pathfinding]\nGroupFormation=Gather\nGatherRaySteps=0\n[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=15,15\nHeight=2\nLandType=Clear\n[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Ground\n";
    let compiled = compile_ini("s3-deck-gather.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..16)
                .flat_map(|y| {
                    (0..16).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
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
    let spawns = [(1, 1), (8, 1), (1, 8)]
        .into_iter()
        .map(|(x, y)| InitialEntitySpawn {
            cell: CellCoord { x, y },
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
    let units: Vec<_> = sim.entities().collect();
    sim.step(&[Command::MoveOnSurface {
        house: HouseId(0),
        entities: units.clone(),
        target: engine_map::SurfaceNode {
            surface: engine_map::SurfaceId(7),
            cell: CellCoord { x: 12, y: 12 },
        },
        append: false,
    }])
    .unwrap();
    assert_eq!(sim.movement_work().orders_accepted, 1);
    for _ in 0..150 {
        sim.step(&[]).unwrap();
    }
    for (unit, expected) in units.into_iter().zip([
        CellCoord { x: 12, y: 12 },
        CellCoord { x: 13, y: 12 },
        CellCoord { x: 12, y: 13 },
    ]) {
        let cell = sim.position(unit).unwrap().cell_floor();
        assert_eq!(cell, expected);
        assert_eq!(sim.spatial_pose(unit).unwrap().surface_id, 7);
        assert!(sim.movement_status(unit).unwrap().ready);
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
fn explicit_surface_order_rejects_stale_member_without_moving_live_members() {
    let mut sim = scenario();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Despawn { entity: ids[3] }]).unwrap();
    sim.step(&[Command::MoveOnSurface {
        house: HouseId(0),
        entities: vec![ids[2], ids[3]],
        target: engine_map::SurfaceNode {
            surface: engine_map::SurfaceId(7),
            cell: CellCoord { x: 4, y: 1 },
        },
        append: false,
    }])
    .unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(ids[2]).unwrap().cell_floor(),
        CellCoord { x: 1, y: 1 }
    );
}

#[test]
fn remote_surface_keeps_large_ground_formation_within_budget_and_deterministic() {
    let ini = "[SurfaceSpan:Remote]\nSurfaceId=7\nFrom=60,0\nTo=61,0\nHeight=2\nLandType=Clear\n[SurfaceSpan:Near]\nSurfaceId=7\nFrom=35,40\nTo=45,40\nHeight=2\nLandType=Clear\n[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Ground\n";
    let compiled = compile_ini("remote-ground-formation.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..64)
                .flat_map(|y| {
                    (0..64).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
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
    let start = |mixed| {
        let mut spawns: Vec<_> = (0..16)
            .flat_map(|y| {
                (0..16).map(move |x| InitialEntitySpawn {
                    cell: CellCoord { x: x + 4, y: y + 4 },
                    template,
                    house: HouseId(0),
                    surface_id: 0,
                    facing: 0,
                    health_override: None,
                })
            })
            .collect();
        if mixed {
            spawns.push(InitialEntitySpawn {
                cell: CellCoord { x: 38, y: 40 },
                template,
                house: HouseId(0),
                surface_id: 7,
                facing: 0,
                health_override: None,
            });
        }
        Sim::try_start_on_map(
            compiled.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map.clone(),
            &InitialScene {
                spawns,
                ..InitialScene::default()
            },
            &[],
        )
        .unwrap()
    };
    for (explicit, mixed, reject) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (false, true, true),
    ] {
        let mut a = start(mixed);
        let mut b = start(mixed);
        let ids: Vec<_> = a.entities().collect();
        let target = if reject {
            CellCoord { x: 30, y: 30 }
        } else {
            CellCoord { x: 40, y: 40 }
        };
        let order = if explicit {
            Command::MoveOnSurface {
                house: HouseId(0),
                entities: ids.clone(),
                target: engine_map::SurfaceNode {
                    surface: engine_map::SurfaceId(0),
                    cell: target,
                },
                append: false,
            }
        } else {
            Command::Move {
                house: HouseId(0),
                entities: ids.clone(),
                target,
                append: false,
            }
        };
        a.step(std::slice::from_ref(&order)).unwrap();
        b.step(std::slice::from_ref(&order)).unwrap();
        assert_eq!(a.movement_work().orders_accepted, usize::from(!reject));
        assert!(
            a.movement_work().candidate_checks < 10_000,
            "{:?}",
            a.movement_work()
        );
        assert_eq!(a.state_hash(), b.state_hash());
        let positions: Vec<_> = ids.iter().map(|&id| a.position(id)).collect();
        for _ in 0..20 {
            a.step(&[]).unwrap();
            b.step(&[]).unwrap();
            assert_eq!(a.state_hash(), b.state_hash());
        }
        let moved = ids
            .iter()
            .enumerate()
            .any(|(index, &id)| a.position(id) != positions[index]);
        assert_eq!(moved, !reject);
        if mixed && !reject {
            assert_ne!(
                a.position(*ids.last().unwrap()),
                positions.last().copied().unwrap()
            );
        }
    }
}

#[test]
fn nonexclusive_same_cell_formation_scales_to_twenty_thousand() {
    let ini = "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=1,0\nHeight=2\nLandType=Clear\n[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n[Entity:Ghost]\nOccupiesCell=no\nLocomotor=Ground\n";
    let compiled = compile_ini("nonexclusive-layered-formation.ini", ini).unwrap();
    let template = compiled.symbols.template("Ghost").unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        height: 0,
        edges: 15,
        land_type: 0,
        blocked: false,
    };
    let map = Arc::new(
        StaticMap::from_cells((0..2).map(|x| (CellCoord { x, y: 0 }, terrain)).collect()).unwrap(),
    );
    let mut work = Vec::new();
    for count in [1_000, 5_000, 20_000] {
        let spawns = (0..count)
            .map(|_| InitialEntitySpawn {
                cell: CellCoord { x: 0, y: 0 },
                template,
                house: HouseId(0),
                surface_id: 7,
                facing: 0,
                health_override: None,
            })
            .collect();
        let mut sim = Sim::try_start_on_map(
            compiled.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map.clone(),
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
            entities: ids,
            target: CellCoord { x: 0, y: 0 },
            append: false,
        }])
        .unwrap();
        assert_eq!(
            sim.movement_work().orders_accepted,
            1,
            "{:?}",
            sim.movement_diagnostics()
        );
        assert_eq!(sim.entities().count(), count);
        assert!(
            sim.entities()
                .all(|id| sim.spatial_pose(id).unwrap().surface_id == 7)
        );
        work.push(sim.movement_work().candidate_checks);
    }
    eprintln!("nonexclusive formation candidate checks (1000/5000/20000): {work:?}");
    assert!(work[1] <= work[0] * 6, "{work:?}");
    assert!(work[2] <= work[1] * 5, "{work:?}");
    assert!(work[2] < 65_536, "{work:?}");
}

#[test]
fn large_deck_and_explicit_mixed_formation_stay_bounded_and_move() {
    let ini = "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=39,39\nHeight=2\nLandType=Clear\n[SurfaceLink:Exit]\nFrom=20,20,7\nTo=20,20,0\n[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Ground\n";
    let compiled = compile_ini("large-layered-formation.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..40)
                .flat_map(|y| {
                    (0..40).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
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
    let setup = |mixed: bool| {
        let mut spawns: Vec<_> = (0..16)
            .flat_map(|y| {
                (0..16).map(move |x| InitialEntitySpawn {
                    cell: CellCoord { x: x + 4, y: y + 4 },
                    template,
                    house: HouseId(0),
                    surface_id: if mixed { 0 } else { 7 },
                    facing: 0,
                    health_override: None,
                })
            })
            .collect();
        if mixed {
            spawns.push(InitialEntitySpawn {
                cell: CellCoord { x: 20, y: 20 },
                template,
                house: HouseId(0),
                surface_id: 7,
                facing: 0,
                health_override: None,
            });
        }
        Sim::try_start_on_map(
            compiled.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map.clone(),
            &InitialScene {
                spawns,
                ..InitialScene::default()
            },
            &[],
        )
        .unwrap()
    };
    for mixed in [false, true] {
        let mut a = setup(mixed);
        let mut b = setup(mixed);
        let ids: Vec<_> = a.entities().collect();
        let before: Vec<_> = ids.iter().map(|&id| a.position(id)).collect();
        let target = CellCoord { x: 25, y: 25 };
        let order = if mixed {
            Command::MoveOnSurface {
                house: HouseId(0),
                entities: ids.clone(),
                target: engine_map::SurfaceNode {
                    cell: target,
                    surface: engine_map::SurfaceId(0),
                },
                append: false,
            }
        } else {
            Command::Move {
                house: HouseId(0),
                entities: ids.clone(),
                target,
                append: false,
            }
        };
        a.step(std::slice::from_ref(&order)).unwrap();
        b.step(std::slice::from_ref(&order)).unwrap();
        assert_eq!(
            a.movement_work().orders_accepted,
            1,
            "{:?} {:?}",
            a.movement_diagnostics(),
            a.movement_work()
        );
        assert!(
            a.movement_work().candidate_checks < 65_536,
            "{:?}",
            a.movement_work()
        );
        assert_eq!(a.state_hash(), b.state_hash());
        for _ in 0..15 {
            a.step(&[]).unwrap();
            b.step(&[]).unwrap();
            assert_eq!(a.state_hash(), b.state_hash());
        }
        assert!(
            ids.iter()
                .enumerate()
                .any(|(index, &id)| a.position(id) != before[index])
        );
        if mixed {
            assert_eq!(a.spatial_pose(*ids.last().unwrap()).unwrap().surface_id, 0);
        }
    }
}

#[test]
fn disconnected_deck_members_get_reachable_adjacent_cells() {
    let ini = "[SurfaceSpan:Left]\nSurfaceId=7\nFrom=0,0\nTo=2,0\nHeight=2\nLandType=Clear\n[SurfaceSpan:Right]\nSurfaceId=7\nFrom=4,0\nTo=6,0\nHeight=2\nLandType=Clear\n[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Ground\n";
    let compiled = compile_ini("formation-disconnected.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..7)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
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
