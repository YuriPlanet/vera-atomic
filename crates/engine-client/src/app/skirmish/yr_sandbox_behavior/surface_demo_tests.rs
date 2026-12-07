// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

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
