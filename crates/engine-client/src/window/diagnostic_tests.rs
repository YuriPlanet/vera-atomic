// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{bug_report, debug_overlay};
use crate::{Camera, geometry::Geometry, session::SessionHost, sprite::SpriteScene};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_render_proto::Handle;
use engine_sim::{Command, HouseId, HouseSetup, Position};
use std::collections::BTreeSet;

#[test]
fn overlay_and_bundle_are_read_only_and_replayable() {
    let compilation = engine_schema::compile_ini(
        "test.ini",
        "[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Drive\n",
    )
    .unwrap();
    let template = compilation.symbols.template("Unit").unwrap();
    let map = StaticMap::from_cells(
        (0..8)
            .flat_map(|y| {
                (0..8).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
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
    let mut host = SessionHost::new(
        map,
        compilation,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![Command::Spawn {
            template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits((1_i64 << 32) + (1_i64 << 31)),
                y: SimFixed::from_bits((1_i64 << 32) + (1_i64 << 31)),
            },
        }],
    )
    .unwrap();
    let unit = host.sim().entities().next().unwrap();
    let selected = BTreeSet::from([Handle(unit.to_wire())]);
    host.start_persistent_recording().unwrap();
    let previous = host.snapshot_for(HouseId(0), None);
    host.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target: CellCoord { x: 6, y: 6 },
        append: false,
    }])
    .unwrap();
    let current = host.snapshot_for(HouseId(0), Some(&previous));
    let before = host.sim().state_hash();
    let sprites = SpriteScene::default();
    let mut geometry = Geometry::empty(&sprites);
    debug_overlay::append(false, &mut geometry, &host, &selected);
    assert_eq!(geometry.vertices.capacity(), 0);
    assert_eq!(geometry.commands.capacity(), 0);
    debug_overlay::append(true, &mut geometry, &host, &selected);
    assert!(!geometry.vertices.is_empty());
    assert!(
        geometry
            .vertices
            .iter()
            .all(|v| v.position.iter().all(|p| p.is_finite()))
    );
    assert_eq!(host.sim().state_hash(), before);
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [1.0, 1.0],
    };
    let dir = bug_report::write(
        &host,
        &camera,
        &selected,
        &previous,
        &current,
        Ok(bug_report::Screenshot {
            size: [1, 1],
            rgba: vec![10, 20, 30, 255],
        }),
        None,
    )
    .unwrap()
    .path;
    let result = || {
        assert_eq!(
            crate::app::bundle::verify(&dir).unwrap().last(),
            Some(&before)
        );
        let state: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join("state.json")).unwrap()).unwrap();
        let entity = &state["selected"][0];
        assert_eq!(entity["id"], unit.to_wire());
        assert_eq!(entity["template"], "Unit");
        assert!(!entity["path"].as_array().unwrap().is_empty());
        assert_eq!(entity["goal"], serde_json::json!([6, 6]));
        assert!(entity.get("arc").is_some());
        assert!(entity["occupied"].is_object());
        assert!(entity.get("reserved").is_some());
        let mut decoder = png::Decoder::new(std::io::BufReader::new(
            std::fs::File::open(dir.join("screenshot.png")).unwrap(),
        ))
        .read_info()
        .unwrap();
        let mut pixels = vec![0; decoder.output_buffer_size().unwrap()];
        let frame = decoder.next_frame(&mut pixels).unwrap();
        assert_eq!(&pixels[..frame.buffer_size()], &[10, 20, 30, 255]);
    };
    result();
    std::fs::remove_dir_all(dir).unwrap();
    let failed = bug_report::write(
        &host,
        &camera,
        &selected,
        &previous,
        &current,
        Err("test readback failure".into()),
        None,
    )
    .unwrap();
    assert!(
        failed
            .screenshot_warning
            .as_deref()
            .unwrap()
            .contains("test readback failure")
    );
    assert!(!failed.path.join("screenshot.png").exists());
    let state: serde_json::Value =
        serde_json::from_slice(&std::fs::read(failed.path.join("state.json")).unwrap()).unwrap();
    assert_eq!(state["screenshot"]["status"], "failed");
    assert_eq!(
        crate::app::bundle::verify(&failed.path).unwrap().last(),
        Some(&before)
    );
    std::fs::remove_dir_all(failed.path).unwrap();
    let invalid_image = bug_report::write(
        &host,
        &camera,
        &selected,
        &previous,
        &current,
        Ok(bug_report::Screenshot {
            size: [1, 1],
            rgba: Vec::new(),
        }),
        None,
    )
    .unwrap();
    assert!(invalid_image.screenshot_warning.is_some());
    assert!(!invalid_image.path.join("screenshot.png").exists());
    assert_eq!(
        crate::app::bundle::verify(&invalid_image.path)
            .unwrap()
            .last(),
        Some(&before)
    );
    std::fs::remove_dir_all(invalid_image.path).unwrap();
    host.step(&[]).unwrap();
    assert_eq!(host.snapshot_recording().unwrap().frame_count(), 2);
}

#[test]
fn large_screenshot_extent_is_bounded_without_changing_center() {
    let camera = Camera {
        center: [13.0, -22.0],
        zoom: 2.0,
        size: [7680.0, 4320.0],
    };
    let capture = bug_report::capture_camera(&camera).unwrap();
    assert_eq!(capture.size, [4096.0, 2304.0]);
    assert_eq!(capture.center, camera.center);
    assert!((capture.zoom / capture.size[0] - camera.zoom / camera.size[0]).abs() < 0.000001);
    assert!((capture.zoom / capture.size[1] - camera.zoom / camera.size[1]).abs() < 0.000001);
}

#[test]
fn layered_path_uses_navigation_surface_height_and_reports_nodes() {
    use engine_map::{SurfaceId, SurfaceNode};
    let rules = "[Pathfinding]\nPathSmoothing=Octile\n\
[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=2,1\nTo=2,1\nHeight=1\nLandType=Clear\n\
[SurfaceLink:Up]\nFrom=2,1,0\nTo=2,1,7\nEntryDirections=SE\n\
[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=0.25\nCornerArc=CellArc\n\
[Entity:Mover]\nLocomotor=Drive\n";
    let compilation = engine_schema::compile_ini("layers.ini", rules).unwrap();
    let template = compilation.symbols.template("Mover").unwrap();
    let map = StaticMap::from_cells(
        (0..2)
            .flat_map(|y| {
                (0..3).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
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
    let mut host = SessionHost::new(
        map,
        compilation,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![Command::Spawn {
            template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits(1_i64 << 31),
                y: SimFixed::from_bits(1_i64 << 31),
            },
        }],
    )
    .unwrap();
    let id = host.sim().entities().next().unwrap();
    let before = host.snapshot_for(HouseId(0), None);
    let goal = SurfaceNode {
        cell: CellCoord { x: 2, y: 1 },
        surface: SurfaceId(7),
    };
    host.step(&[Command::MoveOnSurface {
        house: HouseId(0),
        entities: vec![id],
        target: goal,
        append: false,
    }])
    .unwrap();
    let current = host.snapshot_for(HouseId(0), Some(&before));
    let hash = host.sim().state_hash();
    let view = host.sim().debug_movement(id).unwrap();
    assert_eq!(view.goal, Some(goal));
    assert!(
        view.path
            .iter()
            .any(|step| step.node == goal && step.via_link)
    );
    let actual = host.sim().debug_navigation_map().unwrap();
    assert!(host.map().surface_cell(goal).is_none());
    let ground = debug_overlay::node_point(
        actual,
        SurfaceNode {
            cell: goal.cell,
            surface: SurfaceId(0),
        },
    )
    .unwrap();
    let upper = debug_overlay::node_point(actual, goal).unwrap();
    assert_eq!(ground[1] - upper[1], crate::HEIGHT_STEP);
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [1.0, 1.0],
    };
    let selected = BTreeSet::from([Handle(id.to_wire())]);
    let state = bug_report::state(&host, &camera, &selected, &before, &current);
    let entity = &state["selected"][0];
    assert_eq!(entity["goal_surface"], 7);
    assert_eq!(entity["goal_height"], 1);
    assert!(
        entity["path"]
            .as_array()
            .unwrap()
            .iter()
            .any(|step| step["surface"] == 7 && step["height"] == 1 && step["via_link"] == true)
    );
    assert_eq!(host.sim().state_hash(), hash);
    for _ in 0..60 {
        if host.sim().movement_status(id).unwrap().ready {
            break;
        }
        host.step(&[]).unwrap();
    }
    assert_eq!(host.sim().spatial_pose(id).unwrap().surface_id, 7);
    assert!(host.sim().debug_node_occupied(goal));
    let current = host.snapshot_for(HouseId(0), None);
    let state = bug_report::state(&host, &camera, &selected, &current, &current);
    let entity = &state["selected"][0];
    assert_eq!(entity["surface"], 7);
    assert_eq!(entity["occupied"]["surface"], 7);
    assert_eq!(entity["occupied"]["height"], 1);
    assert_eq!(entity["z_q32"], engine_math::terrain_level_z(1).to_bits());
}
