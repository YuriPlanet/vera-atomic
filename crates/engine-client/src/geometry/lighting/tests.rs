// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{geometry::CacheStats, lighting::PointLight};
use engine_render_proto::{
    Cell,
    terrain_art::{TerrainArt, TileImage},
};

#[test]
fn changed_regions_match_full_relight_without_touching_the_map() {
    let terrain = TerrainPacket {
        cells: (0..100)
            .flat_map(|y| {
                (0..100).map(move |x| Cell {
                    x,
                    y,
                    height: 0,
                    blocked: false,
                })
            })
            .collect(),
    };
    let art = TerrainArt {
        palette: None,
        cells: vec![0; terrain.cells.len()],
        tiles: vec![TileImage {
            indices: None,
            ramp: None,
            width: 1,
            height: 1,
            offset_x: 0,
            offset_y: 0,
            rgba: vec![255; 4],
            depth: vec![15],
        }],
    };
    let old = PointLight {
        position: [10.5, 10.5],
        visibility: 256.0,
        intensity: 0.5,
        tint: [0.2, 0.0, 0.0],
    };
    let new = PointLight {
        position: [11.5, 10.5],
        ..old
    };
    for (textured, smooth) in [(false, false), (true, false), (true, true), (false, true)] {
        let build = || {
            if textured {
                StaticGeometry::with_art(&terrain, &art, &CacheStats::default()).unwrap()
            } else {
                StaticGeometry::new(&terrain, &CacheStats::default())
            }
        };
        let mut changed = build();
        changed.relight(
            &terrain,
            Lighting::default(),
            &LightGrid::new(&[old]).with_terrain_smoothing(smooth),
        );
        let ranges = changed.relight_regions(
            &terrain,
            Lighting::default(),
            &LightGrid::new(&[new]).with_terrain_smoothing(smooth),
            &[[9, 9, 12, 12], [10, 9, 13, 12]],
        );
        assert!(ranges.iter().map(|r| r.len()).sum::<usize>() < terrain.cells.len() * 6 / 10);
        assert!(ranges.windows(2).all(|w| w[0].end < w[1].start));
        let mut full = build();
        full.relight(
            &terrain,
            Lighting::default(),
            &LightGrid::new(&[new]).with_terrain_smoothing(smooth),
        );
        assert_eq!(changed.vertices(), full.vertices());
        assert_eq!(changed.texture_vertices(), full.texture_vertices());
        if smooth {
            let dark = LightGrid::default().with_terrain_smoothing(true);
            let ranges =
                changed.relight_regions(&terrain, Lighting::default(), &dark, &[[11, 10, 11, 10]]);
            assert_eq!(ranges.iter().map(|r| r.len()).sum::<usize>(), 9 * 6);
            full.relight(&terrain, Lighting::default(), &dark);
            assert_eq!(changed.vertices(), full.vertices());
            assert_eq!(changed.texture_vertices(), full.texture_vertices());
        }
    }
}
