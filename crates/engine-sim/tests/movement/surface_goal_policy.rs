// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, Sim};
use std::sync::Arc;

fn run(policy: &str, wall: bool) -> CellCoord {
    let ini = format!(
        "[Pathfinding]\n{policy}\n[SurfaceSpan:Remote]\nSurfaceId=7\nFrom=1,0\nTo=2,0\nHeight=2\nLandType=Clear\n[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Ground\n"
    );
    let compiled = compile_ini("surface-goal.ini", &ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let terrain = |x, y| TerrainCell {
        ramp: 0,
        height: 0,
        edges: 15,
        land_type: 0,
        blocked: if wall { x == 5 } else { x == 8 && y == 3 },
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..7)
                .flat_map(|y| (0..10).map(move |x| (CellCoord { x, y }, terrain(x, y))))
                .collect(),
        )
        .unwrap(),
    );
    let scene = InitialScene {
        spawns: vec![InitialEntitySpawn {
            cell: CellCoord { x: 1, y: 3 },
            template,
            house: HouseId(0),
            surface_id: 0,
            facing: 0,
            health_override: None,
        }],
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &scene,
        &[],
    )
    .unwrap();
    let id = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: CellCoord { x: 8, y: 3 },
        append: false,
    }])
    .unwrap();
    for _ in 0..120 {
        sim.step(&[]).unwrap();
    }
    sim.position(id).unwrap().cell_floor()
}

#[test]
fn unrelated_bridge_preserves_blocked_goal_adjacent() {
    assert_eq!(run("BlockedGoal=Adjacent", false), CellCoord { x: 7, y: 3 });
}

#[test]
fn unrelated_bridge_preserves_unreachable_goal_project() {
    assert_eq!(
        run("UnreachableGoal=Project", true),
        CellCoord { x: 4, y: 3 }
    );
}

#[test]
fn unrelated_bridge_preserves_single_teleport() {
    let ini = "[SurfaceSpan:Remote]\nSurfaceId=7\nFrom=1,0\nTo=2,0\nHeight=2\nLandType=Clear\n[Locomotor:Warp]\nMode=Teleport\n[Entity:Unit]\nLocomotor=Warp\n";
    let compiled = compile_ini("surface-teleport.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..4)
                .flat_map(|y| {
                    (0..10).map(move |x| {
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
    let scene = InitialScene {
        spawns: vec![InitialEntitySpawn {
            cell: CellCoord { x: 1, y: 3 },
            template,
            house: HouseId(0),
            surface_id: 0,
            facing: 0,
            health_override: None,
        }],
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &scene,
        &[],
    )
    .unwrap();
    sim.set_presentation_enabled(true);
    let id = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: CellCoord { x: 8, y: 3 },
        append: false,
    }])
    .unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(id).unwrap().cell_floor(),
        CellCoord { x: 8, y: 3 }
    );
    assert_eq!(sim.teleport_seq(id), Some(1));
}

#[test]
fn directional_link_failure_projects_only_after_exact_search() {
    let ini = "[Pathfinding]\nUnreachableGoal=Project\n[SurfaceSpan:Bridge]\nSurfaceId=7\nFrom=1,0\nTo=4,0\nHeight=0\nLandType=Clear\n[SurfaceLink:Up]\nFrom=1,0,0\nTo=1,0,7\nEntryDirections=W\n[SurfaceLink:Down]\nFrom=4,0,7\nTo=4,0,0\n[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Ground\n";
    let compiled = compile_ini("directional-projection.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..6)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            edges: 15,
                            land_type: 0,
                            blocked: x == 2 || x == 3,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let scene = InitialScene {
        spawns: vec![InitialEntitySpawn {
            cell: CellCoord { x: 0, y: 0 },
            template,
            house: HouseId(0),
            surface_id: 0,
            facing: 0,
            health_override: None,
        }],
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &scene,
        &[],
    )
    .unwrap();
    let id = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: CellCoord { x: 5, y: 0 },
        append: false,
    }])
    .unwrap();
    for _ in 0..40 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.spatial_pose(id).unwrap().surface_id, 0);
    assert_eq!(
        sim.position(id).unwrap().cell_floor(),
        CellCoord { x: 1, y: 0 }
    );
}

#[test]
fn unrelated_bridge_projects_around_permanent_structural_seal() {
    let ini = "[Pathfinding]\nUnreachableGoal=Project\n[SurfaceSpan:Remote]\nSurfaceId=7\nFrom=1,0\nTo=2,0\nHeight=2\nLandType=Clear\n[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Ground\n[Entity:Wall]\nFootprint=Rect(1,1)\n";
    let compiled = compile_ini("surface-structural.ini", ini).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let wall = compiled.symbols.template("Wall").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..7)
                .flat_map(|y| {
                    (0..10).map(move |x| {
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
    let spawn = |template, x, y, house| InitialEntitySpawn {
        cell: CellCoord { x, y },
        template,
        house,
        surface_id: 0,
        facing: 0,
        health_override: None,
    };
    let mut spawns = vec![spawn(unit, 1, 3, HouseId(0))];
    spawns.extend((0..7).map(|y| spawn(wall, 5, y, HouseId(1))));
    let scene = InitialScene {
        spawns,
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        map,
        &scene,
        &[],
    )
    .unwrap();
    let id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(unit))
        .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: CellCoord { x: 8, y: 3 },
        append: false,
    }])
    .unwrap();
    for _ in 0..100 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(id).unwrap().cell_floor(),
        CellCoord { x: 4, y: 3 }
    );
}

#[test]
fn unrelated_bridge_does_not_project_for_temporary_unit_seal() {
    let ini = "[Pathfinding]\nUnreachableGoal=Project\n[SurfaceSpan:Remote]\nSurfaceId=7\nFrom=1,0\nTo=2,0\nHeight=2\nLandType=Clear\n[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n[Status:Stop]\nModifiers=MoveSpeed(0)\n[Event:Freeze]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Stop)\n[Entity:Unit]\nLocomotor=Ground\n[Entity:Blocker]\nLocomotor=Ground\nEvents=Freeze\n";
    let compiled = compile_ini("surface-temporary-seal.ini", ini).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let blocker = compiled.symbols.template("Blocker").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..7)
                .flat_map(|y| {
                    (0..10).map(move |x| {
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
    let spawn = |template, x, y, house| InitialEntitySpawn {
        cell: CellCoord { x, y },
        template,
        house,
        surface_id: 0,
        facing: 0,
        health_override: None,
    };
    let mut spawns = vec![spawn(unit, 1, 3, HouseId(0))];
    spawns.extend((0..7).map(|y| spawn(blocker, 5, y, HouseId(1))));
    let scene = InitialScene {
        spawns,
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        map,
        &scene,
        &[],
    )
    .unwrap();
    let id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(unit))
        .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: CellCoord { x: 8, y: 3 },
        append: false,
    }])
    .unwrap();
    for _ in 0..100 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(id).unwrap().cell_floor(),
        CellCoord { x: 1, y: 3 }
    );
}

#[test]
fn unrelated_bridge_keeps_ground_direct_probe() {
    let ini = "[SurfaceSpan:Remote]\nSurfaceId=7\nFrom=1,0\nTo=2,0\nHeight=2\nLandType=Clear\n[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Ground\n";
    let compiled = compile_ini("surface-direct.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..256)
                .flat_map(|y| {
                    (0..512).map(move |x| {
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
    let scene = InitialScene {
        spawns: vec![InitialEntitySpawn {
            cell: CellCoord { x: 1, y: 3 },
            template,
            house: HouseId(0),
            surface_id: 0,
            facing: 0,
            health_override: None,
        }],
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &scene,
        &[],
    )
    .unwrap();
    let id = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: CellCoord { x: 500, y: 3 },
        append: false,
    }])
    .unwrap();
    let work = sim.movement_work();
    assert!(work.straight_checks > 0);
    assert_eq!(work.search_pops, 0);
    assert_eq!(work.corridor_checks, 0);
    assert_eq!(work.zone_build_cells, 0);
    for _ in 0..510 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(id).unwrap().cell_floor(),
        CellCoord { x: 500, y: 3 }
    );
}

#[test]
fn ordinary_upper_move_to_closed_surface_obeys_blocked_goal() {
    for (policy, expected_x) in [("Adjacent", 1), ("Fail", 0)] {
        let ini = format!(
            "[Pathfinding]\nBlockedGoal={policy}\n[SurfaceSpan:Open]\nSurfaceId=7\nFrom=0,1\nTo=1,1\nHeight=0\nLandType=Clear\n[SurfaceSpan:Closed]\nSurfaceId=7\nFrom=2,1\nTo=2,1\nHeight=0\nLandType=Clear\n[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Ground\n[Entity:Controller]\nOccupiesCell=no\nEvents=Close\n[Event:Close]\nEvent=OnSpawn\nEffect=Eff_SetSurfaceSpan(Closed,false,Reject)\n"
        );
        let compiled = compile_ini("surface-closed-goal.ini", &ini).unwrap();
        let unit = compiled.symbols.template("Unit").unwrap();
        let controller = compiled.symbols.template("Controller").unwrap();
        let map = Arc::new(
            StaticMap::from_cells(
                (0..3)
                    .flat_map(|y| {
                        (0..4).map(move |x| {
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
        let spawn = |template, cell, surface_id| InitialEntitySpawn {
            cell,
            template,
            house: HouseId(0),
            surface_id,
            facing: 0,
            health_override: None,
        };
        let scene = InitialScene {
            spawns: vec![
                spawn(unit, CellCoord { x: 0, y: 1 }, 7),
                spawn(controller, CellCoord { x: 0, y: 0 }, 0),
            ],
            ..InitialScene::default()
        };
        let mut sim = Sim::try_start_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
            &scene,
            &[],
        )
        .unwrap();
        let id = sim
            .entities()
            .find(|&id| sim.template(id) == Some(unit))
            .unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: CellCoord { x: 2, y: 1 },
            append: false,
        }])
        .unwrap();
        for _ in 0..40 {
            sim.step(&[]).unwrap();
        }
        let pose = sim.spatial_pose(id).unwrap();
        assert_eq!(pose.surface_id, 7, "{policy}");
        assert_eq!(
            pose.position.cell_floor(),
            CellCoord {
                x: expected_x,
                y: 1
            },
            "{policy}"
        );
    }
}

#[test]
fn layered_projection_budget_terminates_and_later_move_progresses() {
    use engine_sim::MovementDiagnosticKind;

    let ini = "[Pathfinding]\nBlockedGoal=Adjacent\n[SurfaceSpan:Remote]\nSurfaceId=7\nFrom=1,0\nTo=2,0\nHeight=2\nLandType=Clear\n[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Ground\n";
    let compiled = compile_ini("surface-projection-budget.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..512)
                .flat_map(|y| {
                    (0..512).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                edges: 15,
                                land_type: 0,
                                blocked: x == 511 && y == 511,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let scene = InitialScene {
        spawns: [CellCoord { x: 0, y: 0 }, CellCoord { x: 0, y: 2 }]
            .into_iter()
            .map(|cell| InitialEntitySpawn {
                cell,
                template,
                house: HouseId(0),
                surface_id: 0,
                facing: 0,
                health_override: None,
            })
            .collect(),
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &scene,
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: CellCoord { x: 511, y: 511 },
        append: false,
    }])
    .unwrap();
    let mut budget_frames = Vec::new();
    for frame in 0..150 {
        let commands = if frame == 1 {
            vec![Command::Move {
                house: HouseId(0),
                entities: vec![ids[1]],
                target: CellCoord { x: 3, y: 2 },
                append: false,
            }]
        } else {
            Vec::new()
        };
        sim.step(&commands).unwrap();
        if sim
            .movement_diagnostics()
            .iter()
            .any(|d| d.entity == Some(ids[0]) && d.kind == MovementDiagnosticKind::SearchBudget)
        {
            budget_frames.push(frame);
        }
    }
    assert!(
        !budget_frames.is_empty(),
        "expected projection budget exhaustion"
    );
    assert!(
        budget_frames.len() <= 8,
        "unbounded retries: {budget_frames:?}"
    );
    assert!(
        budget_frames.last().copied().unwrap() < 100,
        "request did not terminate: {budget_frames:?}"
    );
    assert!(sim.movement_status(ids[0]).unwrap().ready);
    assert_eq!(
        sim.position(ids[1]).unwrap().cell_floor(),
        CellCoord { x: 3, y: 2 }
    );
}

#[test]
fn incompatible_surface_start_keeps_order_until_override_is_removed() {
    let ini = "[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:G]\nMode=Ground\nSpeedPerTick=0.5\n\
[Locomotor:W]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Water\n\
[Status:Water]\nOverrideLocomotor=W\n\
[Event:On]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_ValueGT(Counter(Self,Switch),0)\nEffect=Eff_ApplyStatus(Self,Water)\n\
[Event:Off]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_ValueLT(Counter(Self,Switch),1)\nEffect=Eff_RemoveStatus(Self,Water)\n\
[SurfaceSpan:Bridge]\nSurfaceId=7\nFrom=1,1\nTo=4,1\nHeight=2\nLandType=Clear\n\
[Entity:Unit]\nLocomotor=G\nCounters=Switch\nEvents=On,Off\n";
    for surface_id in [0, 7] {
        let compiled = compile_ini("surface-idle-override.ini", ini).unwrap();
        let template = compiled.symbols.template("Unit").unwrap();
        let switch = compiled.symbols.counter("Switch").unwrap();
        let terrain = TerrainCell {
            ramp: 0,
            height: 0,
            edges: 15,
            land_type: 0,
            blocked: false,
        };
        let map = Arc::new(
            StaticMap::from_cells(
                (0..3)
                    .flat_map(|y| (0..6).map(move |x| (CellCoord { x, y }, terrain)))
                    .collect(),
            )
            .unwrap(),
        );
        let scene = InitialScene {
            spawns: vec![InitialEntitySpawn {
                cell: CellCoord { x: 1, y: 1 },
                template,
                house: HouseId(0),
                surface_id,
                facing: 0,
                health_override: None,
            }],
            ..InitialScene::default()
        };
        let mut sim = Sim::try_start_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
            &scene,
            &[],
        )
        .unwrap();
        let id = sim.entities().next().unwrap();
        sim.step(&[Command::AddCounter {
            target: engine_sim::ScopeTarget::Entity(id),
            counter: switch,
            delta: 1,
        }])
        .unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: CellCoord { x: 4, y: 1 },
            append: false,
        }])
        .unwrap();
        for _ in 0..8 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.position(id).unwrap().cell_floor(),
            CellCoord { x: 1, y: 1 },
            "surface {surface_id}"
        );
        sim.step(&[Command::AddCounter {
            target: engine_sim::ScopeTarget::Entity(id),
            counter: switch,
            delta: -1,
        }])
        .unwrap();
        for _ in 0..40 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.position(id).unwrap().cell_floor(),
            CellCoord { x: 4, y: 1 },
            "surface {surface_id}"
        );
    }
}
