// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn node(surface: u16, x: i32, y: i32) -> SurfaceNode {
    SurfaceNode {
        surface: SurfaceId(surface),
        cell: cell(x, y),
    }
}
fn position(x: i32, y: i32) -> Position {
    Position::at_cell_center(cell(x, y))
}
fn setup(span: &str, corridor: bool) -> (Sim, engine_schema::TemplateId) {
    let ini = format!(
        "[Pathfinding]\nCornerMode=Strict\nDiagonalStepCost=2000\nIdleAllyCost=1\n{span}\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Track\n"
    );
    let compiled = engine_schema::compile_ini("yield-surface.ini", &ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        height: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let map = StaticMap::from_cells(
        (0..3)
            .flat_map(|y| {
                (0..5).map(move |x| {
                    (
                        cell(x, y),
                        engine_map::TerrainCell {
                            blocked: corridor
                                && ((y == 1 && x == 2) || (y == 0 && x == 0) || (y == 2 && x != 1)),
                            ..terrain
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        std::sync::Arc::new(map),
    )
    .unwrap();
    (sim, template)
}

#[test]
fn remote_ini_surface_does_not_make_idle_ground_yield_panic() {
    let (mut sim, template) = setup(
        "[SurfaceSpan:Remote]\nSurfaceId=7\nFrom=4,0\nTo=4,0\nHeight=2\nLandType=Clear",
        true,
    );
    sim.step(&[
        Command::Spawn {
            template,
            house: HouseId(0),
            position: position(0, 1),
        },
        Command::Spawn {
            template,
            house: HouseId(0),
            position: position(4, 1),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ids[1]],
        target: cell(1, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..20 {
        if sim.movement_status(ids[1]).unwrap().ready {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(ids[1]), Some(position(1, 1)));
    sim.step(&[]).unwrap();
    let blocker = sim.registry.get(ids[1]).unwrap();
    let unit = sim.movement.units.get(blocker.slot).unwrap();
    assert!(unit.path.is_empty());
    assert!(
        matches!(unit.path, route::Route::Flat(_)),
        "a route staying on ground keeps the flat representation"
    );
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: cell(4, 1),
        append: false,
    }])
    .unwrap();
    let mut awarded = sim.movement_work().yields_awarded > 0;
    for _ in 0..20 {
        if awarded {
            break;
        }
        sim.step(&[]).unwrap();
        awarded |= sim.movement_work().yields_awarded > 0;
    }
    assert!(
        awarded,
        "requester must actually trigger an idle ally yield"
    );
    let unit = sim.movement.units.get(blocker.slot).unwrap();
    let reserved = unit.reserved().unwrap();
    assert_eq!(reserved.surface, SurfaceId(0));
    assert_eq!(unit.path.front_step().unwrap().node, reserved.node());
    for _ in 0..20 {
        if sim.position(ids[0]) == Some(position(4, 1)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(ids[0]), Some(position(4, 1)));
    assert_eq!(sim.spatial_pose(ids[1]).unwrap().surface_id, 0);
    assert_ne!(sim.position(ids[1]), Some(position(1, 1)));
}

#[test]
fn stacked_blockers_yield_only_on_requesters_surface() {
    let (mut sim, template) = setup(
        "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=2,2\nHeight=2\nLandType=Clear",
        false,
    );
    sim.step(&[
        Command::Spawn {
            template,
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::SpawnOnSurface {
            template,
            house: HouseId(0),
            position: position(0, 1),
            surface_id: 7,
        },
        Command::SpawnOnSurface {
            template,
            house: HouseId(0),
            position: position(2, 1),
            surface_id: 7,
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let ground = sim.registry.get(ids[0]).unwrap();
    let requester = sim.registry.get(ids[1]).unwrap();
    let deck_blocker = sim.registry.get(ids[2]).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ids[2]],
        target: cell(1, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..20 {
        if sim.movement_status(ids[2]).unwrap().ready {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(ids[2]), Some(position(1, 1)));
    let route = &sim.movement.units.get(deck_blocker.slot).unwrap().path;
    assert!(route.is_empty() && matches!(route, route::Route::Surface(_)));
    assert!(!sim.request_directional_yield(
        requester,
        node(7, 0, 1),
        node(7, 1, 1),
        node(0, 1, 1),
        &[cell(0, 1), cell(1, 1)]
    ));
    assert!(!sim.movement.active.contains(ground.slot as usize));
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ids[1]],
        target: cell(2, 1),
        append: false,
    }])
    .unwrap();
    let mut awarded = sim.movement_work().yields_awarded > 0;
    for _ in 0..20 {
        if awarded {
            break;
        }
        sim.step(&[]).unwrap();
        awarded |= sim.movement_work().yields_awarded > 0;
    }
    assert!(
        awarded,
        "the deck requester must trigger a same-layer yield"
    );
    assert!(!sim.movement.active.contains(ground.slot as usize));
    assert_eq!(sim.position(ids[0]), Some(position(1, 1)));
    let unit = sim.movement.units.get(deck_blocker.slot).unwrap();
    let lease = unit.reserved().unwrap();
    assert_eq!(lease.surface, SurfaceId(7));
    assert_eq!(unit.path.front_step().unwrap().node, lease.node());
}

#[test]
fn yield_can_take_only_an_authored_walk_exit_and_releases_it_on_cancel() {
    let (mut sim, template) = setup(
        "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=1,1\nTo=1,1\nHeight=2\nLandType=Clear\n[SurfaceLink:Exit]\nFrom=1,1,7\nTo=2,1,0",
        false,
    );
    sim.step(&[
        Command::Spawn {
            template,
            house: HouseId(0),
            position: position(0, 1),
        },
        Command::SpawnOnSurface {
            template,
            house: HouseId(0),
            position: position(1, 1),
            surface_id: 7,
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect();
    let exit = node(0, 2, 1);
    let source = node(7, 1, 1);
    assert!(!sim.try_yield_actor_to(
        ids[0],
        ids[1],
        source,
        &[],
        None,
        None,
        false,
        Some(node(0, 1, 1))
    ));
    for cancel in [true, false] {
        assert!(sim.try_yield_actor(ids[0], ids[1], source, &[], None, None, false));
        assert!(sim.movement.occupants_node(exit).contains(&Some(ids[1])));
        if cancel {
            assert!(sim.movement.cancel_pending_yield(ids[1]));
            assert!(!sim.movement.occupants_node(exit).contains(&Some(ids[1])));
        } else {
            for _ in 0..20 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(
                sim.movement.anchors[ids[1].slot as usize]
                    .as_ref()
                    .unwrap()
                    .placement
                    .unwrap()
                    .node(),
                exit
            );
            assert!(!sim.movement.occupants_node(source).contains(&Some(ids[1])));
            assert_eq!(
                sim.movement.entity_leases(ids[1]).iter().flatten().count(),
                1
            );
        }
    }
}

#[test]
fn occupied_ramp_exit_yields_to_incoming_order_without_moving_underpass() {
    let (mut sim, template) = setup(
        "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=1,0\nTo=4,2\nHeight=2\nLandType=Clear\n[SurfaceLink:Up]\nFrom=0,1,0\nTo=1,1,7",
        false,
    );
    let spawn = |x, surface_id| Command::SpawnOnSurface {
        surface_id,
        house: HouseId(0),
        template,
        position: position(x, 1),
    };
    sim.step(&[spawn(0, 0), spawn(1, 7), spawn(1, 0)]).unwrap();
    let ids = sim.entities().collect::<Vec<_>>();
    sim.step(&[Command::MoveOnSurface {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: node(7, 4, 1),
        append: false,
    }])
    .unwrap();
    let mut awards = 0;
    for _ in 0..80 {
        awards += sim.movement_work().yields_awarded;
        assert_eq!(sim.position(ids[2]), Some(position(1, 1)));
        sim.step(&[]).unwrap();
    }
    assert!(awards >= 1);
    assert_eq!(sim.position(ids[0]), Some(position(4, 1)));
    for id in ids {
        let entity = sim.registry.get(id).unwrap();
        assert_eq!(
            sim.movement.entity_leases(entity).iter().flatten().count(),
            1
        );
    }
}
