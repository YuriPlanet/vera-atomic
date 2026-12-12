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
    let art = TerrainArt {
        palette: Some(palette),
        cells: vec![0, 1],
        tiles: vec![
            tile(indices, rgba),
            tile(Vec::new(), [0, 20, 200, 255].repeat(1800)),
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
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                alternate_fog: None,
                cycle: Some((240, 246, phase)),
                cycle_step: false,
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
    assert_eq!(before.draw_calls.terrain, 1);
    assert_eq!(after.draw_calls.terrain, 1);
    assert_eq!(stats.builds(), 1);

    // A map without water index planes keeps a tiny GPU fallback and must not
    // animate even if the caller enables cycling.
    let mut unindexed_art = art.clone();
    unindexed_art.tiles[0].indices.clear();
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
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                alternate_fog: None,
                cycle: Some((240, 246, phase)),
                cycle_step: false,
            },
        ))
        .unwrap()
    };
    assert_eq!(render_unindexed(0).rgba, render_unindexed(1).rgba);
}
