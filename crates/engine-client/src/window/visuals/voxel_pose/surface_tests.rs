// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::tests::{PoseSource, actor};
use super::*;
use engine_render_proto::Layer;
use std::sync::Arc;

#[test]
fn upper_surface_uses_its_own_ramp_for_body_and_shadow() {
    use crate::{session::SessionHost, terrain::TerrainIndex, window::visuals::SceneVisuals};
    use engine_map::{CellCoord, StaticMap, SurfaceCell, SurfaceId, SurfaceNode, TerrainCell};
    use engine_render_proto::{
        Cell, TerrainPacket,
        terrain_art::{TerrainArt, TileImage},
    };
    use engine_sim::HouseSetup;

    let rules = engine_schema::compile_ini("rules", "[Entity:Tank]\n").unwrap();
    let config = VisualConfig::compile(
        "v",
        "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nShadow=yes\n",
        &rules.rules,
        &rules.symbols,
    )
    .unwrap();
    let template = rules.symbols.template("Tank").unwrap().0;
    let coord = CellCoord { x: 0, y: 0 };
    let cell = |height, ramp| TerrainCell {
        height,
        blocked: false,
        edges: 15,
        land_type: 0,
        ramp,
    };
    let map = StaticMap::from_cells(vec![
        (coord, cell(0, 1)),
        (CellCoord { x: 1, y: 0 }, cell(0, 0)),
    ])
    .unwrap()
    .with_topology(
        vec![
            SurfaceCell {
                node: SurfaceNode {
                    surface: SurfaceId(1),
                    cell: coord,
                },
                terrain: cell(2, 0),
            },
            SurfaceCell {
                node: SurfaceNode {
                    surface: SurfaceId(2),
                    cell: coord,
                },
                terrain: cell(2, 2),
            },
        ],
        vec![],
    )
    .unwrap();
    let host = SessionHost::new(
        map,
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![],
    )
    .unwrap();
    let terrain = TerrainPacket {
        cells: vec![Cell {
            x: 0,
            y: 0,
            height: 0,
            blocked: false,
        }],
    };
    let art = TerrainArt {
        palette: None,
        cells: vec![0],
        tiles: vec![TileImage {
            indices: None,
            ramp: Some(crate::app::retail::tile_ramp(3)),
            width: 1,
            height: 1,
            offset_x: 0,
            offset_y: 0,
            rgba: vec![255; 4],
            depth: vec![0],
        }],
    };
    let index = TerrainIndex::with_art(&terrain, &art).unwrap();
    for (surface, map_host, expected_ramp) in [
        (1, Some(&host), Some(0)),
        (2, Some(&host), Some(2)),
        (1, None, None),
    ] {
        let mut visuals = SceneVisuals::load(config.clone(), &PoseSource, None).unwrap();
        let mut tank = actor(1, template, 1_i64 << 31, 1_i64 << 31, 0, 0);
        tank.layer = Layer::Ground;
        tank.surface_id = surface;
        let packet = RenderFramePacket {
            frame: 1,
            entities: vec![tank],
            ..Default::default()
        };
        visuals
            .update_with_terrain(&packet, &[], &[], Some(&index), map_host)
            .unwrap();
        let actual_body = Arc::clone(&visuals.sprites.instances.last().unwrap().frame);
        let actual_shadow = Arc::clone(
            &visuals
                .sprites
                .instances
                .iter()
                .find(|s| s.frame.darken())
                .unwrap()
                .frame,
        );
        let (config, assets) = visuals.assets.as_mut().unwrap();
        let gradient = expected_ramp
            .and_then(|r| crate::visuals::voxel::pose::ground_gradient(r, tank.x, tank.y))
            .unwrap_or([0, 0]);
        let expected = assets
            .resolve_frame_with_voxel(
                config,
                &tank,
                crate::visuals::VisualPose::Idle { elapsed_frames: 0 },
                expected_ramp,
                false,
                VoxelOverrides {
                    ground_gradient: Some(gradient),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(
            Arc::ptr_eq(&actual_body, &expected.frame),
            "surface {surface}"
        );
        assert!(
            Arc::ptr_eq(&actual_shadow, expected.shadow.as_ref().unwrap()),
            "surface {surface}"
        );
        let base = assets
            .resolve_frame_with_voxel(
                config,
                &tank,
                crate::visuals::VisualPose::Idle { elapsed_frames: 0 },
                Some(1),
                false,
                VoxelOverrides {
                    ground_gradient: crate::visuals::voxel::pose::ground_gradient(
                        1, tank.x, tank.y,
                    ),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_ne!(
            actual_body, base.frame,
            "surface {surface} must not inherit the lower slope"
        );
        assert_ne!(
            actual_shadow,
            base.shadow.unwrap(),
            "surface {surface} shadow must follow its receiver"
        );
    }
}
