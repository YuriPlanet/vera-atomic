// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A four-level foreground bank covers two columns of visible water.
use super::*;
use engine_render_proto::terrain_art::{SurfaceIndices, SurfaceKind};

const SIDE: i32 = 24;
const BANK: i32 = 12;

fn shore(packet: &TerrainPacket, depth: u8) -> StaticGeometry {
    let mut water = tile();
    water.indices = Some(SurfaceIndices {
        palette_row: 0,
        kind: SurfaceKind::Water,
        pixels: vec![240; water.depth.len()],
    });
    let mut palette = vec![0; 1024];
    palette[240 * 4..242 * 4].copy_from_slice(&[192, 192, 192, 255, 192, 224, 24, 255]);
    let mut bank = tile();
    bank.depth.fill(depth);
    // Equal red gives a continuous brightness reference across materials.
    // The other channels distinguish the winning surface under partial fog.
    for pixel in bank.rgba.as_chunks_mut::<4>().0 {
        if pixel[3] != 0 {
            pixel[..3].copy_from_slice(&[192, 128, 64]);
        }
    }
    let art = TerrainArt {
        palette: Some(palette),
        cells: packet
            .cells
            .iter()
            .map(|c| u32::from(c.x >= BANK))
            .collect(),
        tiles: vec![water, bank],
    };
    StaticGeometry::with_art(packet, &art, &CacheStats::default()).unwrap()
}

fn visibility(packet: &TerrainPacket, hidden: u8, smooth: bool) -> FogRender {
    let cells = packet
        .cells
        .iter()
        .map(|c| if c.x >= BANK { hidden } else { 2 })
        .collect();
    let mut fog = map(cells, SIDE as u32);
    fog.smooth_edges = smooth;
    fog
}

fn pixel(frame: &[u8], camera: &Camera, x: usize, y: usize) -> [u8; 3] {
    let i = (y * camera.size[0] as usize + x) * 4;
    frame[i..i + 3].try_into().unwrap()
}

fn check_shore(camera: &Camera, sharp: &[u8], soft: &[u8], bank: [u8; 3]) {
    // At z=0 the bank first covers x=10. Its projected edge slopes -1/2.
    // Locate the actual TMP raster edge to include fractional zoom rounding.
    let [cx, cy] = camera.screen(crate::project(10., 10., 0.));
    for dx in (-40..=40).step_by(5) {
        let x = (cx + dx as f32 * camera.zoom) as usize;
        let line = (cy - (x as f32 + 0.5 - cx) * 0.5).round() as usize;
        let hard = |y| pixel(sharp, camera, x, y);
        let lit = |y| pixel(soft, camera, x, y);
        let edge = (line - 3..=line + 3)
            .find(|&y| hard(y) == [0; 3])
            .unwrap_or_else(|| panic!("missing projected bank {camera:?} x={x}"));
        let start = edge - (40. * camera.zoom) as usize;
        let end = edge + (18. * camera.zoom) as usize;
        let context = format!("{camera:?} bank={bank:?} x={x} edge={edge}");
        assert_eq!(lit(start), [192; 3], "darkened open water {context}");
        let mut levels = BTreeSet::new();
        for y in start..edge {
            assert_eq!(hard(y), [192; 3], "unexpected hard edge {context} y={y}");
            let [r, g, b] = lit(y);
            assert_eq!([g, b], [r; 2], "sampled bank colour {context} y={y}");
            let next = lit(y + 1)[0];
            assert!(
                next <= r.saturating_add(3) && r.abs_diff(next) <= (192 - bank[0]) / 4,
                "brightness jump {r} -> {next} {context} y={y}"
            );
            if r > bank[0] && r < 192 {
                levels.insert(r);
            }
        }
        assert!(levels.len() >= 5, "short transition {levels:?} {context}");
        for y in edge..=end {
            assert_eq!(hard(y), [0; 3], "hard shroud leak {context} y={y}");
            assert_eq!(lit(y), bank, "foreground leak {context} y={y}");
        }
    }
}

fn check_water_pan(gpu: &TestRenderer, packet: &TerrainPacket, terrain: &StaticGeometry) {
    let camera = Camera {
        center: crate::project(10., 10., 0.),
        zoom: 1.25,
        size: [320., 288.],
    };
    let before = render(gpu, &camera, packet, terrain, visibility(packet, 0, true));
    // Translate by exactly 80 screen pixels. Palette rotation changes green
    // and blue so the matching red profiles can only come from the fog.
    let mut shifted = camera;
    shifted.center[0] += 64.;
    let index = TerrainIndex::new(packet);
    let frame = RenderFramePacket::default();
    let scene = SpriteScene::default();
    let mut geo = geometry::build_with_sprites(
        &shifted,
        &index,
        terrain,
        (&frame, &[], &scene),
        &BTreeSet::new(),
        None,
        &[],
    );
    geo.set_fog(Some(visibility(packet, 0, true)));
    let steady = pollster::block_on(profile_offscreen(&shifted, terrain, &geo, 1)).unwrap();
    assert_eq!(
        steady.draw_calls.fog_projection, 0,
        "stable view must reuse the mask"
    );
    let alternate = visibility(packet, 1, true);
    let changed = pollster::block_on(profile_offscreen_fog_changes(
        &shifted, terrain, &geo, &alternate, 1,
    ))
    .unwrap();
    assert_eq!(
        changed.draw_calls.fog_projection,
        changed.draw_calls.terrain + 2
    );
    assert_eq!(rgb(&steady.rgba, &shifted, [11.5, 10.5]), [0; 3]);
    assert_eq!(rgb(&changed.rgba, &shifted, [11.5, 10.5]), [96, 64, 32]);
    let after = gpu.render_cycle(
        &shifted,
        terrain,
        &geo,
        Some(TerrainPhase::rotating(240, 241, 1)),
    );
    assert_eq!(rgb(&after, &shifted, [8.5, 8.5]), [192, 224, 24]);
    for x in 128..248 {
        for y in 64..192 {
            let a = pixel(&before, &camera, x, y);
            let b = pixel(&after, &shifted, x - 80, y);
            assert!(
                a[0].abs_diff(b[0]) <= 2,
                "pan drift {x},{y}: {a:?} -> {b:?}"
            );
            if y >= 146 && x >= 160 {
                assert_eq!(b, [0; 3], "cycling water leaked at {x},{y}");
            }
        }
    }
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_smooth_fog_follows_depth_winning_cliff_while_panning() {
    let packet = TerrainPacket {
        cells: (0..SIDE)
            .flat_map(|y| {
                (0..SIDE).map(move |x| Cell {
                    x,
                    y,
                    height: if x >= BANK { 4 } else { 0 },
                    blocked: x >= BANK,
                })
            })
            .collect(),
    };
    let gpu = TestRenderer::new();
    let terrain = shore(&packet, 15);
    // TMP depth grows away from the camera. A difference greater than 60
    // reverses the winner without changing draw order or projected coverage.
    let recessed = shore(&packet, 95);
    for (zoom, pan) in [(0.75, -0.375), (1.25, 0.), (1.25, 19.625), (2., -11.25)] {
        let mut center = crate::project(10., 10., 0.);
        center[0] += pan;
        center[1] += pan * 0.125;
        let camera = Camera {
            center,
            zoom,
            size: [320., 288.],
        };
        let draw = |mesh, hidden, smooth| {
            render(
                &gpu,
                &camera,
                &packet,
                mesh,
                visibility(&packet, hidden, smooth),
            )
        };
        let sharp = draw(&terrain, 0, false);
        check_shore(&camera, &sharp, &draw(&terrain, 0, true), [0; 3]);
        check_shore(&camera, &sharp, &draw(&terrain, 1, true), [96, 64, 32]);
        let water = draw(&recessed, 0, true);
        assert_eq!(rgb(&water, &camera, [10.5, 10.5]), [192; 3], "{camera:?}");
    }
    check_water_pan(&gpu, &packet, &terrain);
}
