// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Exercise real GPU rasterization, including the final tile ownership check.
mod cliffs;
mod tips;
use super::*;
use crate::{
    geometry::{self, FogRender},
    lighting::{LightGrid, Lighting, PointLight},
    sprite::SpriteScene,
    terrain::TerrainIndex,
};
use engine_render_proto::{
    Cell, RenderFramePacket, TerrainPacket,
    fog::{FogMode, FogView},
    terrain_art::{TerrainArt, TileImage},
};
use std::collections::BTreeSet;

pub(super) fn tile() -> TileImage {
    let mut rgba = vec![0; 60 * 30 * 4];
    for y in 0..30i32 {
        for x in 0..60i32 {
            if (x * 2 - 59).abs() + (y * 2 - 29).abs() * 2 <= 60 {
                let offset = ((y * 60 + x) * 4) as usize;
                rgba[offset..offset + 4].copy_from_slice(&[192, 192, 192, 255]);
            }
        }
    }
    TileImage {
        indices: None,
        ramp: None,
        width: 60,
        height: 30,
        offset_x: 0,
        offset_y: 0,
        rgba,
        depth: vec![15; 1800],
    }
}

fn render(
    gpu: &TestRenderer,
    camera: &Camera,
    packet: &TerrainPacket,
    terrain: &StaticGeometry,
    fog: FogRender,
) -> Vec<u8> {
    let scene = SpriteScene::default();
    let frame = RenderFramePacket::default();
    let index = TerrainIndex::new(packet);
    let mut geo = geometry::build_with_sprites(
        camera,
        &index,
        terrain,
        (&frame, &[], &scene),
        &BTreeSet::new(),
        None,
        &[],
    );
    geo.set_fog(Some(fog));
    gpu.render(camera, terrain, &geo)
}

pub(super) fn map(cells: Vec<u8>, width: u32) -> FogRender {
    let mut fog = FogRender::new(
        FogView {
            observer: 0,
            allied_houses: 1,
            mode: FogMode::ShroudAndFog,
            min: [0, 0],
            width,
            height: cells.len() as u32 / width,
            cells: cells.into(),
        },
        [0; 3],
        0.5,
    );
    fog.smooth_edges = true;
    fog
}

fn rgb(screen: &[u8], camera: &Camera, xy: [f32; 2]) -> [u8; 3] {
    let [x, y] = camera.screen(crate::project(xy[0], xy[1], 0.));
    let i = (y as usize * camera.size[0] as usize + x as usize) * 4;
    screen[i..i + 3].try_into().unwrap()
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_smooth_fog_covers_all_neighborhoods_without_revealing_the_hidden_side() {
    // Each test cell has its own eight neighbours, avoiding 256 submissions.
    let mut packet = TerrainPacket::default();
    let mut cells = vec![2; 48 * 48];
    let offsets = [
        (0, -1),
        (1, 0),
        (0, 1),
        (-1, 0),
        (-1, -1),
        (1, -1),
        (1, 1),
        (-1, 1),
    ];
    for mask in 0..256 {
        let x = (mask % 16) * 3 + 1;
        let y = (mask / 16) * 3 + 1;
        packet.cells.push(Cell {
            x,
            y,
            height: 0,
            blocked: false,
        });
        for (i, (dx, dy)) in offsets.iter().enumerate() {
            if mask & (1 << i) != 0 {
                cells[((y + dy) * 48 + x + dx) as usize] = 0;
            }
        }
    }
    let art = TerrainArt {
        palette: None,
        cells: vec![0; 256],
        tiles: vec![tile()],
    };
    let terrain = StaticGeometry::with_art(&packet, &art, &CacheStats::default()).unwrap();
    let gpu = TestRenderer::new();
    let camera = Camera {
        center: crate::project(24., 24., 0.),
        zoom: 1.25,
        size: [3500., 1760.],
    };
    let mut out = render(&gpu, &camera, &packet, &terrain, map(cells.clone(), 48));
    for (mask, c) in packet.cells.iter().enumerate() {
        let center = [c.x as f32 + 0.5, c.y as f32 + 0.5];
        let light = rgb(&out, &camera, center)[0];
        assert!(light > 0, "lost isolated cell {mask}");
        if mask == 0 {
            assert_eq!(light, 192);
        }
        for (i, &(dx, dy)) in offsets.iter().enumerate() {
            if mask & (1 << i) == 0 {
                continue;
            }
            let edge = rgb(
                &out,
                &camera,
                [center[0] + dx as f32 * 0.455, center[1] + dy as f32 * 0.455],
            )[0];
            assert!(
                edge < 20,
                "bright seam mask {mask} edge {i} brightness {edge}"
            );
        }
        cells[(c.y * 48 + c.x) as usize] = 0;
    }
    out = render(&gpu, &camera, &packet, &terrain, map(cells, 48));
    for pixel in out.as_chunks::<4>().0 {
        assert_eq!(&pixel[..3], &[0; 3]);
    }
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_smooth_fog_diagonals_keep_the_hidden_shoulder_uniform_while_panning() {
    let packet = TerrainPacket {
        cells: (0..24)
            .flat_map(|y| {
                (0..24).map(move |x| Cell {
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
        cells: vec![0; packet.cells.len()],
        tiles: vec![tile()],
    };
    let terrain = StaticGeometry::with_art(&packet, &art, &CacheStats::default()).unwrap();
    let gpu = TestRenderer::new();
    // Equal x-y runs vertically through projected cells. Sampling all rows
    // catches the alternating peaks between diamond centres and corners.
    for (zoom, pan) in [(0.75, -0.375), (1.0, 0.), (1.5, 0.), (2., 0.3125)] {
        let mut center = crate::project(12., 12., 0.);
        center[0] += pan;
        let camera = Camera {
            center,
            zoom,
            size: [240., 160.],
        };
        for (hidden, expected) in [(0u8, 0u8), (1, 96)] {
            let cells = packet
                .cells
                .iter()
                .map(|c| if c.x > c.y { hidden } else { 2 })
                .collect();
            let pixels = render(&gpu, &camera, &packet, &terrain, map(cells, 24));
            let mut near = usize::MAX;
            let mut far = 0;
            for (y, row) in pixels.as_chunks::<{ 240 * 4 }>().0.iter().enumerate() {
                let sample = |x: usize| row[x * 4];
                let full = (120.0 + zoom * (8. - pan)).ceil() as usize;
                let tick = (120.0 - zoom * (36. + pan)).floor() as usize;
                assert!(sample(tick) > 175, "lost interior {zoom} {hidden} y={y}");
                let middle = (tick..=full)
                    .find(|&x| sample(x) <= 192 - (192 - expected) / 2)
                    .unwrap();
                near = near.min(middle);
                far = far.max(middle);
                for (x, p) in row.as_chunks::<4>().0.iter().enumerate().skip(full) {
                    assert_eq!(
                        p[..3],
                        [expected; 3],
                        "zoom={zoom} hidden={hidden} x={x} y={y}"
                    );
                }
            }
            // Bound the full spread of the contour over all row phases in
            // logical pixels. One extra pixel allows for raster rounding.
            assert!(
                far - near <= (5. * zoom).ceil() as usize + 1,
                "zoom={zoom} hidden={hidden} {near}..{far}"
            );
        }
    }
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_smooth_fog_and_light_can_be_switched_independently() {
    let cells = (0..9)
        .flat_map(|y| {
            (0..9).map(move |x| Cell {
                x,
                y,
                height: 0,
                blocked: false,
            })
        })
        .collect();
    let packet = TerrainPacket { cells };
    let art = TerrainArt {
        palette: None,
        cells: vec![0; 81],
        tiles: vec![tile()],
    };
    let mut terrain = StaticGeometry::with_art(&packet, &art, &CacheStats::default()).unwrap();
    let gpu = TestRenderer::new();
    let camera = Camera {
        center: crate::project(4.5, 4.5, 0.),
        zoom: 1.5,
        size: [840., 440.],
    };
    let lamp = PointLight {
        position: [2.5, 4.5],
        visibility: 128.,
        intensity: 0.5,
        tint: [0., 0., 0.4],
    };
    let profile = Lighting {
        ambient: 0.5,
        ..Lighting::default()
    };
    for lights in [true, false] {
        terrain.relight(
            &packet,
            profile,
            &LightGrid::new(&[lamp]).with_terrain_smoothing(lights),
        );
        for edges in [true, false] {
            let mut cells = vec![2; 81];
            for y in 0..9 {
                cells[y * 9 + 5] = 0;
                cells[y * 9 + 8] = 1;
            }
            let mut fog = map(cells, 9);
            fog.smooth_edges = edges;
            let pixels = render(&gpu, &camera, &packet, &terrain, fog);
            let sample = |x| rgb(&pixels, &camera, [x, 4.5])[0];
            assert_eq!(sample(5.5), 0, "dark band between two visible areas");
            assert_eq!(sample(4.7) < 80, edges, "inward black edge");
            assert_eq!(sample(7.7) < 90, edges, "inward dynamic fog edge");
            assert_eq!(
                sample(3.16) > 98,
                lights,
                "illumination crosses the boundary"
            );
            assert!(sample(2.5) > 166, "lamp centre");
        }
    }
}
