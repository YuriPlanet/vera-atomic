// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

// C12 reference: src/app/input/cursor.rs and src/app/input/context_order/queue.rs
// both resolve the screen point before selecting cursor feedback or issuing a move.
// This regression checks one shared depth hit through the client command and simulation.
#[test]
fn overlapping_ground_records_use_visible_hit_for_preview_and_move() {
    let scene = SceneFile::read(&scenario_file("surface-demo-scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&scenario_file("surface-demo-rules.ini")).unwrap();
    let map =
        crate::app::scenario::map::load_scenario_map(&scenario_file("yrsandbox.map"), None, &scene)
            .unwrap();
    let mut session = ScenarioSession::from_map_with_scene(map.map, Some(&rules), &scene).unwrap();
    let host = &mut session.host;
    let tank_type = host.symbols().template("HeavyTank").unwrap();
    let ground = host
        .sim()
        .entities()
        .find(|&id| {
            host.sim().template(id) == Some(tank_type)
                && host.sim().spatial_pose(id).unwrap().surface_id == 0
        })
        .unwrap();
    let cell = engine_render_proto::Cell {
        x: 86,
        y: 54,
        height: 0,
        blocked: false,
    };
    let terrain = engine_render_proto::TerrainPacket {
        cells: vec![
            cell,
            engine_render_proto::Cell {
                blocked: true,
                ..cell
            },
        ],
    };
    let camera = crate::Camera::fit(&terrain, [800.0, 600.0]);
    let index = crate::terrain::TerrainIndex::new(&terrain);
    let screen = camera.screen(crate::project_cell(cell.x, cell.y, cell.height));
    assert!(!index.is_walkable_cell(cell.x, cell.y));
    let (picked, walkable) = index.pick_movement_cell(&camera, screen).unwrap();
    assert_eq!((picked, walkable), ((86, 54), true));
    let selected = [engine_render_proto::Handle(ground.to_wire())]
        .into_iter()
        .collect();
    let commands = host
        .move_commands_for_selection(
            &host.snapshot(),
            PLAYER,
            &selected,
            CellCoord {
                x: picked.0,
                y: picked.1,
            },
            walkable,
        )
        .unwrap();
    assert!(
        matches!(commands.as_slice(), [Command::Move { entities, .. }] if entities == &[ground])
    );
    host.step(&commands).unwrap();
    for _ in 0..30 {
        if host.sim().position(ground).unwrap().cell_floor() == (CellCoord { x: 86, y: 54 }) {
            break;
        }
        host.step(&[]).unwrap();
    }
    assert_eq!(
        host.sim().position(ground).unwrap().cell_floor(),
        CellCoord { x: 86, y: 54 }
    );
}

#[test]
fn ordinary_click_moves_two_selected_deck_units_to_ground() {
    let scene = SceneFile::read(&scenario_file("surface-demo-scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&scenario_file("surface-demo-rules.ini")).unwrap();
    let map =
        crate::app::scenario::map::load_scenario_map(&scenario_file("yrsandbox.map"), None, &scene)
            .unwrap();
    let mut session = ScenarioSession::from_map_with_scene(map.map, Some(&rules), &scene).unwrap();
    let host = &mut session.host;
    let tank_type = host.symbols().template("HeavyTank").unwrap();
    host.step(&[Command::SpawnOnSurface {
        template: tank_type,
        house: PLAYER,
        position: engine_sim::Position {
            x: engine_math::SimFixed::from_bits((85_i64 << 32) + (1 << 31)),
            y: engine_math::SimFixed::from_bits((54_i64 << 32) + (1 << 31)),
        },
        surface_id: 7,
    }])
    .unwrap();
    let tanks: Vec<_> = host
        .sim()
        .entities()
        .filter(|&id| {
            host.sim().template(id) == Some(tank_type)
                && host.sim().spatial_pose(id).unwrap().surface_id == 7
        })
        .collect();
    assert_eq!(tanks.len(), 2);
    let selected = tanks
        .iter()
        .map(|id| engine_render_proto::Handle(id.to_wire()))
        .collect();
    let target = CellCoord { x: 88, y: 54 };
    let commands = host
        .move_commands_for_selection(&host.snapshot(), PLAYER, &selected, target, true)
        .unwrap();
    assert!(
        matches!(commands.as_slice(), [Command::MoveOnSurface { entities, .. }] if entities.len() == 2)
    );
    host.step(&commands).unwrap();
    for _ in 0..100 {
        if tanks.iter().all(|&id| {
            host.sim().spatial_pose(id).unwrap().surface_id == 0
                && host.sim().movement_status(id).unwrap().ready
        }) {
            break;
        }
        host.step(&[]).unwrap();
    }
    let mut cells: Vec<_> = tanks
        .iter()
        .map(|&id| {
            let pose = host.sim().spatial_pose(id).unwrap();
            assert_eq!(
                pose.surface_id,
                0,
                "movement={:?}",
                host.sim().movement_diagnostics()
            );
            pose.position.cell_floor()
        })
        .collect();
    cells.sort_unstable();
    assert_eq!(
        cells,
        vec![target, CellCoord { x: 89, y: 54 }],
        "movement={:?}",
        host.sim().movement_diagnostics()
    );
}

#[test]
fn surface_demo_authored_ini_spawns_two_layers_and_repeats_transactions() {
    let scene = SceneFile::read(&scenario_file("surface-demo-scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&scenario_file("surface-demo-rules.ini")).unwrap();
    let map =
        crate::app::scenario::map::load_scenario_map(&scenario_file("yrsandbox.map"), None, &scene)
            .unwrap();
    let mut session = ScenarioSession::from_map_with_scene(map.map, Some(&rules), &scene).unwrap();
    let host = &mut session.host;
    let tank_type = host.symbols().template("HeavyTank").unwrap();
    let tanks: Vec<_> = host
        .sim()
        .entities()
        .filter(|&id| host.sim().template(id) == Some(tank_type))
        .collect();
    assert_eq!(tanks.len(), 2);
    let ground = *tanks
        .iter()
        .find(|&&id| host.sim().spatial_pose(id).unwrap().surface_id == 0)
        .unwrap();
    let upper = *tanks
        .iter()
        .find(|&&id| host.sim().spatial_pose(id).unwrap().surface_id == 7)
        .unwrap();
    assert_eq!(host.sim().position(ground), host.sim().position(upper));
    let frame = host.snapshot();
    let selected = [ground, upper]
        .into_iter()
        .map(|id| engine_render_proto::Handle(id.to_wire()))
        .collect();
    let target = CellCoord { x: 85, y: 54 };
    let commands = host
        .move_commands_for_selection(&frame, PLAYER, &selected, target, false)
        .unwrap();
    assert_eq!(
        commands,
        vec![Command::Move {
            house: PLAYER,
            entities: vec![upper],
            target,
            append: false
        }]
    );
    host.step(&commands).unwrap();
    for _ in 0..40 {
        if host.sim().position(upper).unwrap().cell_floor() == target {
            break;
        }
        host.step(&[]).unwrap();
    }
    assert_eq!(
        host.sim().position(upper).unwrap().cell_floor(),
        target,
        "movement={:?}, status={:?}, events={:?}",
        host.sim().movement_diagnostics(),
        host.sim().movement_status(upper),
        host.sim().diagnostics()
    );
    assert_eq!(host.sim().spatial_pose(upper).unwrap().surface_id, 7);
    assert_eq!(
        host.sim().position(ground).unwrap().cell_floor(),
        CellCoord { x: 84, y: 54 }
    );
    let leave = CellCoord { x: 88, y: 54 };
    let frame = host.snapshot();
    let upper_only = [engine_render_proto::Handle(upper.to_wire())]
        .into_iter()
        .collect();
    let commands = host
        .move_commands_for_selection(&frame, PLAYER, &upper_only, leave, true)
        .unwrap();
    assert_eq!(
        commands,
        vec![Command::MoveOnSurface {
            house: PLAYER,
            entities: vec![upper],
            target: engine_map::SurfaceNode {
                cell: leave,
                surface: engine_map::SurfaceId(0)
            },
            append: false,
        }]
    );
    host.step(&commands).unwrap();
    for _ in 0..60 {
        let pose = host.sim().spatial_pose(upper).unwrap();
        if pose.surface_id == 0 && pose.position.cell_floor() == leave {
            break;
        }
        host.step(&[]).unwrap();
    }
    let pose = host.sim().spatial_pose(upper).unwrap();
    assert_eq!(
        (pose.surface_id, pose.position.cell_floor()),
        (0, leave),
        "{:?}",
        host.sim().movement_diagnostics()
    );

    // Re-enter explicitly so the scheduled close can exercise occupied disposal.
    host.step(&[Command::MoveOnSurface {
        house: PLAYER,
        entities: vec![upper],
        target: engine_map::SurfaceNode {
            cell: target,
            surface: engine_map::SurfaceId(7),
        },
        append: false,
    }])
    .unwrap();
    for _ in 0..60 {
        let pose = host.sim().spatial_pose(upper).unwrap();
        if pose.surface_id == 7 && pose.position.cell_floor() == target {
            break;
        }
        host.step(&[]).unwrap();
    }
    let pose = host.sim().spatial_pose(upper).unwrap();
    assert_eq!(
        (pose.surface_id, pose.position.cell_floor()),
        (7, target),
        "{:?}",
        host.sim().movement_diagnostics()
    );
    assert!(host.sim().frame() < 150);
    assert_eq!(house_counter(host, "Money"), 50_000);
    while host.sim().frame() < 156 {
        host.step(&[]).unwrap();
    }
    assert!(host.sim().is_alive(ground));
    assert!(!host.sim().is_alive(upper));
    assert_eq!(house_counter(host, "Money"), 49_999);
    for _ in 0..150 {
        host.step(&[]).unwrap();
    }
    assert_eq!(house_counter(host, "Money"), 50_000);
    for _ in 0..150 {
        host.step(&[]).unwrap();
    }
    assert_eq!(house_counter(host, "Money"), 49_999);
    assert!(host.sim().is_alive(ground));
}
