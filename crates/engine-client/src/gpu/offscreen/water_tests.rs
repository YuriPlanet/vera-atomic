// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{geometry, sprite::SpriteScene, terrain::TerrainIndex};
use engine_render_proto::{
    Cell, RenderFramePacket, TerrainPacket,
    terrain_art::{TerrainArt, TileImage},
};
use std::collections::BTreeSet;

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_water_palette_rotation_preserves_land_and_terrain_batch() {
    let mut palette = vec![0; 1024];
    for i in 0..7 {
        palette[(240 + i) * 4..(241 + i) * 4].copy_from_slice(&[(i * 30) as u8, 20, 200, 255]);
    }
    let mut indices = vec![0; 1800];
    let mut rgba = vec![0; 7200];
    for y in 0..30 {
        for x in 0..60 {
            let i = (x / 8).min(6);
            indices[y * 60 + x] = (240 + i) as u8;
            rgba[(y * 60 + x) * 4..(y * 60 + x + 1) * 4]
                .copy_from_slice(&palette[(240 + i) * 4..(241 + i) * 4]);
        }
    }
    let tile = |indices, rgba| TileImage {
        indices,
        ramp: None,
        width: 60,
        height: 30,
        offset_x: 0,
        offset_y: 0,
        rgba,
        depth: vec![15; 1800],
    };
    // Land deliberately has the same RGB as palette entry 240. It has no water
    // index plane, so matching palette colors alone cannot make it animate.
    palette.resize(2048, 0);
    for i in 0..7 {
        palette[(256 + 240 + i) * 4..(256 + 241 + i) * 4].copy_from_slice(&[
            4,
            200,
            10 + i as u8,
            255,
        ]);
    }
    let art = TerrainArt {
        palette: Some(palette),
        cells: vec![0, 1, 2],
        tiles: vec![
            tile(
                Some(engine_render_proto::terrain_art::SurfaceIndices {
                    palette_row: 0,
                    kind: engine_render_proto::terrain_art::SurfaceKind::Water,
                    pixels: indices,
                }),
                rgba,
            ),
            tile(None, [0, 20, 200, 255].repeat(1800)),
            tile(
                Some(engine_render_proto::terrain_art::SurfaceIndices {
                    palette_row: 1,
                    kind: engine_render_proto::terrain_art::SurfaceKind::Water,
                    pixels: vec![240; 1800],
                }),
                [4, 200, 10, 255].repeat(1800),
            ),
        ],
    };
    let packet = TerrainPacket {
        cells: vec![
            Cell {
                x: 0,
                y: 0,
                height: 0,
                blocked: false,
            },
            Cell {
                x: 1,
                y: 0,
                height: 0,
                blocked: false,
            },
            Cell {
                x: 0,
                y: 1,
                height: 0,
                blocked: false,
            },
        ],
    };
    let stats = CacheStats::default();
    let terrain = StaticGeometry::with_art(&packet, &art, &stats).unwrap();
    let index = TerrainIndex::with_art(&packet, &art).unwrap();
    let camera = Camera {
        center: [15.0, 22.5],
        zoom: 1.0,
        size: [160.0, 100.0],
    };
    let frame = RenderFramePacket::default();
    let sprites = SpriteScene::default();
    let geo = geometry::build_with_sprites(
        &camera,
        &index,
        &terrain,
        (&frame, &[], &sprites),
        &BTreeSet::new(),
        None,
        &[],
    );
    let render = |phase| {
        pollster::block_on(render_profile(
            &camera,
            &terrain,
            &geo,
            1,
            false,
            1.0,
            ProfileStyle {
                cycle: Some(TerrainPhase::rotating(240, 246, phase)),
                ..ProfileStyle::STANDARD
            },
        ))
        .unwrap()
    };
    let before = render(0);
    let after = render(1);
    let pixel = |data: &[u8], x: usize, y: usize| -> [u8; 4] {
        data[(y * 160 + x) * 4..(y * 160 + x + 1) * 4]
            .try_into()
            .unwrap()
    };
    for i in 0..7 {
        let x = 38 + i * 8;
        assert_eq!(pixel(&before.rgba, x, 38), [(i * 30) as u8, 20, 200, 255]);
        assert_eq!(
            pixel(&after.rgba, x, 38),
            [(((i + 1) % 7) * 30) as u8, 20, 200, 255]
        );
    }
    assert_eq!(pixel(&before.rgba, 100, 65), [0, 20, 200, 255]);
    assert_eq!(pixel(&after.rgba, 100, 65), [0, 20, 200, 255]);
    assert_eq!(pixel(&before.rgba, 25, 65), [4, 200, 10, 255]);
    assert_eq!(pixel(&after.rgba, 25, 65), [4, 200, 11, 255]);
    assert_eq!(before.draw_calls.terrain, 1);
    assert_eq!(after.draw_calls.terrain, 1);
    assert_eq!(stats.builds(), 1);

    // A map without water index planes keeps a tiny GPU fallback and must not
    // animate even if the caller enables cycling.
    let mut unindexed_art = art.clone();
    unindexed_art.tiles[0].indices = None;
    unindexed_art.tiles[2].indices = None;
    let unindexed =
        StaticGeometry::with_art(&packet, &unindexed_art, &CacheStats::default()).unwrap();
    assert!(unindexed.texture().unwrap().indices.is_empty());
    let unindexed_geometry = geometry::build_with_sprites(
        &camera,
        &index,
        &unindexed,
        (&frame, &[], &sprites),
        &BTreeSet::new(),
        None,
        &[],
    );
    let render_unindexed = |phase| {
        pollster::block_on(render_profile(
            &camera,
            &unindexed,
            &unindexed_geometry,
            1,
            false,
            1.0,
            ProfileStyle {
                cycle: Some(TerrainPhase::rotating(240, 246, phase)),
                ..ProfileStyle::STANDARD
            },
        ))
        .unwrap()
    };
    assert_eq!(render_unindexed(0).rgba, render_unindexed(1).rgba);
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_shore_moves_only_on_the_wet_side_of_a_mixed_tile() {
    use engine_render_proto::terrain_art::{SurfaceIndices, SurfaceKind};
    let mut palette = vec![0; 1024];
    let gray = [80, 80, 80, 255];
    for index in [1, 2] {
        palette[index * 4..index * 4 + 4].copy_from_slice(&gray);
    }
    let tile = |indices| TileImage {
        indices,
        ramp: None,
        width: 60,
        height: 30,
        offset_x: 0,
        offset_y: 0,
        rgba: gray.repeat(1800),
        depth: vec![15; 1800],
    };
    // Identical RGB on both sides and on open water. Only the material and
    // palette index distinguish the wet half of the mixed bank.
    palette.resize(2048, 0);
    for i in 0..7 {
        palette[(256 + 240 + i) * 4..(256 + 241 + i) * 4].copy_from_slice(&[
            4,
            200,
            10 + i as u8,
            255,
        ]);
    }
    let art = TerrainArt {
        palette: Some(palette),
        cells: vec![1],
        tiles: vec![
            tile(Some(SurfaceIndices {
                palette_row: 0,
                kind: SurfaceKind::Water,
                pixels: vec![1; 1800],
            })),
            tile(Some(SurfaceIndices {
                palette_row: 0,
                kind: SurfaceKind::Bank,
                pixels: (0..1800).map(|n| if n % 60 < 30 { 1 } else { 2 }).collect(),
            })),
        ],
    };
    let packet = TerrainPacket {
        cells: vec![Cell {
            x: 0,
            y: 0,
            height: 0,
            blocked: false,
        }],
    };
    let terrain = StaticGeometry::with_art(&packet, &art, &CacheStats::default()).unwrap();
    let index = TerrainIndex::with_art(&packet, &art).unwrap();
    let camera = Camera {
        center: [0., 15.],
        zoom: 1.,
        size: [60., 30.],
    };
    let frame = RenderFramePacket::default();
    let sprites = SpriteScene::default();
    let geo = geometry::build_with_sprites(
        &camera,
        &index,
        &terrain,
        (&frame, &[], &sprites),
        &BTreeSet::new(),
        None,
        &[],
    );
    let render = |time_ms| {
        pollster::block_on(render_profile(
            &camera,
            &terrain,
            &geo,
            1,
            false,
            1.,
            ProfileStyle {
                cycle: Some(TerrainPhase {
                    palette: None,
                    shore: Some(crate::gpu::terrain::ShorePhase {
                        time_ms,
                        period_ms: 2000,
                        reach: 10,
                        gain: 28,
                    }),
                }),
                ..ProfileStyle::STANDARD
            },
        ))
        .unwrap()
    };
    let first = render(400);
    let next = render(1100);
    assert_eq!((first.draw_calls.terrain, next.draw_calls.terrain), (1, 1));
    let mut changed = 0;
    for (i, (a, b)) in first
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(next.rgba.as_chunks::<4>().0)
        .enumerate()
    {
        if (20..30).contains(&(i % 60)) {
            changed += usize::from(a != b);
        } else {
            assert_eq!(*a, gray);
            assert_eq!(*b, gray);
        }
    }
    assert!(changed > 0);
}
