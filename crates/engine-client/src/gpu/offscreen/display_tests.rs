// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10.5 H1. UnitClass::Draw_It (src/unit.cpp:2443–2459) separates voxel and
//! shape artwork. Tactical::Render_Shroud (src/tactical.cpp:639–657) clips the
//! visibility pass. Smooth edges, lighting and VXL-only FXAA are Atomic extensions
//! per docs/milestones/m10-5-in-game.md. These are synthetic, offscreen samples.

use super::*;
use crate::{
    geometry::{self, FogRender},
    lighting::{LightGrid, Lighting, PointLight},
    project, project_cell,
    sidebar::SidebarDraw,
    sidebar_render::append_sidebar,
    sprite::{SpriteFrame, SpriteScene},
    terrain::TerrainIndex,
    visuals::voxel::fixtures::synthetic,
};
use engine_render_proto::{Cell, RenderFramePacket, TerrainPacket, terrain_art::TerrainArt};

#[test]
fn offscreen_extent_preserves_area_and_obeys_device_dimensions() {
    let limit = 8192;
    for [w, h] in [[5120, 1440], [4096, 4096], [8192, 2048], [1, 1]] {
        assert_eq!(offscreen_size([w as f32, h as f32], limit), Ok([w, h]));
    }
    for size in [
        [8193., 1.],
        [1., 4097.],
        [8192., 2049.],
        [4097., 4096.],
        [0., 10.],
        [20., -1.],
        [0.5, 1.],
        [2., 3.5],
        [f32::INFINITY, 1.],
        [1., f32::NAN],
    ] {
        assert!(offscreen_size(size, limit).is_err(), "{size:?}");
    }
    assert!(offscreen_size([5120., 1440.], 4096).is_err());
    assert!(offscreen_size([640., 1025.], 1024).is_err());
}

const SIDE: usize = 81;
const CENTER: f32 = 40.5;
const RAIL: f32 = 80.;
const RED: [u8; 4] = [255, 0, 0, 255];
const HUD: [u8; 4] = [255, 0, 255, 255];
const SAMPLES: usize = 4;

fn artwork() -> SpriteScene {
    // Force an unambiguous ownership colour on the actual projected VXL/HVA
    // limbs. Depth, alpha and occlusion still go through normal sprite batches.
    let mut instances = Vec::new();
    for (i, frame) in synthetic().frames(4).into_iter().step_by(2).enumerate() {
        assert!(frame.voxel && frame.voxel_request().is_some());
        let mut part = fxaa_tests::item(10 + i as u64, frame);
        let delta = (i as f32 - 1.) * 0.5;
        part.position = [38.5 + delta, 38.5 - delta, 0.];
        part.depth_offset = 256.;
        part.tint = [1., 0., 0.];
        part.color_mask = [255, 0, 0];
        instances.push(part);
    }
    // Blue non-voxel artwork, green opaque and translucent foreground strips.
    for (id, x, w, rgba, depth) in [
        (1, -72, 144, [20, 48, 90, 255], 128.),
        (2, -4, 4, [30, 220, 10, 255], 384.),
        (3, 26, 4, [30, 220, 10, 128], 384.),
    ] {
        let n = w as usize * 40;
        let mut layer = fxaa_tests::item(
            id,
            SpriteFrame::new(w, 40, x, -20, rgba.repeat(n), vec![0.; n]),
        );
        layer.position = [38.5, 38.5, 0.];
        layer.depth_offset = depth;
        instances.push(layer);
    }
    SpriteScene { instances }
}

fn terrain() -> (TerrainPacket, TerrainIndex, StaticGeometry, FogRender) {
    let mut visibility = vec![2; SIDE * SIDE];
    let mut cells = Vec::new();
    for y in 0..SIDE {
        visibility[y * SIDE + 41] = 0;
        visibility[y * SIDE + 44] = 1;
        for x in 0..SIDE {
            cells.push(Cell {
                x: x as i32,
                y: y as i32,
                height: 0,
                blocked: false,
            });
        }
    }
    let packet = TerrainPacket { cells };
    let art = TerrainArt {
        palette: None,
        cells: vec![0; SIDE * SIDE],
        tiles: vec![smooth_tests::tile()],
    };
    let index = TerrainIndex::with_art(&packet, &art).unwrap();
    let terrain = StaticGeometry::with_art(&packet, &art, &CacheStats::default()).unwrap();
    (
        packet,
        index,
        terrain,
        smooth_tests::map(visibility, SIDE as u32),
    )
}

fn view([w, h]: [u32; 2], index: &TerrainIndex) -> Camera {
    let [x, y] = project(CENTER, CENTER, 0.);
    let camera = Camera {
        center: [x + RAIL * 0.5, y],
        size: [w as f32, h as f32],
        zoom: h as f32 / 720.,
    };
    let extra = match w {
        3440 => 440.,
        5120 => 1280.,
        _ => 0.,
    };
    let half = (1280. - RAIL) * 0.5 + extra / camera.zoom;
    for (u, dx) in [(0., -half), (camera.size[0] - RAIL * camera.zoom, half)] {
        for (v, dy) in [(0., -360.), (camera.size[1], 360.)] {
            let [a, b] = camera.world([u, v]);
            assert!((a - x - dx).abs() < 0.01 && (b - y - dy).abs() < 0.01);
        }
    }
    for cell in [(40, 40), (31, 48), (48, 31)] {
        let screen = camera.screen(project_cell(cell.0, cell.1, 0));
        assert_eq!(index.pick_walkable(&camera, screen), Some(cell));
    }
    camera
}

fn overlay(camera: &Camera, g: &mut Geometry<'_>) {
    let [w, h] = camera.size;
    let edge = w - RAIL * camera.zoom;
    g.set_world_clip([0., 0., edge, h]);
    let [x, y] = camera.screen(project(38.5, 38.5, 0.));
    let rect = |rect| SidebarDraw::Rect {
        rect,
        color: [1., 0., 1., 1.],
    };
    append_sidebar(
        g,
        camera,
        &[rect([edge, 0., w, h]), rect([x - 18., y, x + 18., y + 1.])],
    );
}

fn pixels(camera: &Camera, a: &[u8], b: &[u8], edges: bool, lighting: bool) {
    let [w, h] = camera.size.map(|n| n as usize);
    assert_eq!(a.len(), w * h * 4);
    assert_eq!(a.len(), b.len());
    let before = a.as_chunks::<4>().0;
    let after = b.as_chunks::<4>().0;
    let mut visible = 0;
    let mut softened = 0;
    for (i, (source, target)) in before.iter().zip(after).enumerate() {
        if *source == RED {
            visible += 1;
        }
        if source != target {
            assert_eq!(
                *source,
                RED,
                "non-VXL pixel at ({},{}) {source:?} -> {target:?}",
                i % w,
                i / w
            );
            assert_eq!(target[3], 255);
            softened += 1;
        }
    }
    assert!(softened > 0 && softened <= visible);
    let at = |x: usize, y: usize| before[y * w + x];
    let edge = w - (camera.zoom * RAIL) as usize;
    for y in [0, h / 2, h - 1] {
        assert_ne!(at(edge - 1, y), HUD);
        assert_eq!(at(edge, y), HUD);
        assert_eq!(at(w - 1, y), HUD);
    }
    let [cx, cy] = camera.screen(project(38.5, 38.5, 0.));
    let sample = |dx: f32, dy: f32| {
        at(
            (cx + dx * camera.zoom) as usize,
            (cy + dy * camera.zoom) as usize,
        )
    };
    assert_eq!(sample(0., 0.), HUD);
    assert_eq!(sample(-2., 10.), [30, 220, 10, 255]);
    assert_eq!(sample(-65., 10.), [20, 48, 90, 255]);
    let blend = sample(28., 10.);
    assert!(blend[1] > 48 && blend[1] < 220 && blend[2] > 10);
    let ground = |x| {
        let [u, v] = camera.screen(project(x, CENTER, 0.));
        at(u as usize, v as usize)[0]
    };
    assert_eq!(ground(41.5), 0);
    assert_eq!(ground(40.7) < 80, edges);
    assert_eq!(ground(43.7) < 90, edges);
    assert_eq!(ground(39.16) > 98, lighting);
    eprintln!(
        "ownership {w}x{h} edges={edges} smooth_light={lighting} vxl_px={visible} filtered_px={softened} changed_non_vxl=0"
    );
}

fn sample(
    gpu: &TestRenderer,
    camera: &Camera,
    terrain: &StaticGeometry,
    g: &Geometry<'_>,
    pass: usize,
) -> Vec<u8> {
    // Record the first submission as warm-up. None of the repeated samples
    // include pipeline setup or the final readback. Segments are CPU wall time.
    let profile = pollster::block_on(render_profile(
        camera,
        terrain,
        g,
        SAMPLES + 1,
        false,
        1.,
        ProfileStyle {
            context: Some(&gpu.0),
            ..ProfileStyle::STANDARD
        },
    ))
    .unwrap();
    let calls = profile.draw_calls;
    assert_eq!(calls.vxl_fxaa, usize::from(g.vxl_fxaa));
    assert!(
        calls.terrain > 0
            && calls.dynamic > 0
            && calls.opaque_sprites > 0
            && calls.transparent_sprites > 0
    );
    let refusals = profile.scene_refusals(g);
    assert!(
        refusals.iter().all(|(_, count)| *count == 0),
        "{refusals:?}"
    );
    let wall: Vec<_> = profile.frame_times[1..]
        .iter()
        .map(Duration::as_micros)
        .collect();
    let fog: Vec<_> = profile.fog_update_times[1..]
        .iter()
        .map(Duration::as_micros)
        .collect();
    let mut phases = [Duration::ZERO; 5];
    for s in profile.segments.iter().skip(1) {
        phases[0] += s.dynamic_upload;
        phases[1] += s.sprite_prepare;
        phases[2] += s.encode;
        phases[3] += s.submit;
        phases[4] += s.wait;
    }
    let cpu =
        (!profile.segments.is_empty()).then(|| phases.map(|p| p.as_micros() / SAMPLES as u128));
    let [w, h] = camera.size;
    eprintln!(
        "{w}x{h} pass={pass} fxaa={} warm_us={} frame_us={wall:?} fog_us={fog:?} mean_upload_sprite_encode_submit_wait_us={cpu:?} draws={calls:?} sprites={:?} refusals={refusals:?} last_world_upload_bytes={}",
        g.vxl_fxaa,
        profile.frame_times[0].as_micros(),
        profile.sprite_counts,
        profile.world_upload_bytes
    );
    profile.rgba
}

#[test]
#[ignore = "requires a graphics adapter supporting a 5120-pixel render target"]
fn gpu_display_fxaa_resolution_matrix() {
    let gpu = TestRenderer::new();
    eprintln!(
        "display {} {:?} warmup=1 measured={SAMPLES} units=CPU_wall_us (no GPU timestamps or VRAM measurement)",
        gpu.0.0.name, gpu.0.0.backend
    );
    let (packet, index, mut terrain, mut fog) = terrain();
    let scene = artwork();
    let frame = RenderFramePacket::default();
    let lamp = PointLight {
        position: [38.5, CENTER],
        visibility: 128.,
        intensity: 0.5,
        tint: [0., 0., 0.4],
    };
    let light = Lighting {
        ambient: 0.5,
        ..Default::default()
    };
    // Exercise the eight independent combinations at 1080p. At all five
    // sizes profile the same fully lit, smooth-edge frame in both directions.
    for (edges, lighting) in [(false, false), (false, true), (true, false), (true, true)] {
        fog.smooth_edges = edges;
        terrain.relight(
            &packet,
            light,
            &LightGrid::new(&[lamp]).with_terrain_smoothing(lighting),
        );
        for size in [
            [1920, 1080],
            [2560, 1440],
            [3840, 2160],
            [3440, 1440],
            [5120, 1440],
        ] {
            let camera = view(size, &index);
            let start = Instant::now();
            let mut g = geometry::build_with_sprites(
                &camera,
                &index,
                &terrain,
                (&frame, &[], &scene),
                &Default::default(),
                None,
                &[],
            );
            g.set_fog(Some(fog.clone()));
            overlay(&camera, &mut g);
            eprintln!(
                "display {size:?} smooth_edges={edges} smooth_light={lighting} build_geometry_us={}",
                start.elapsed().as_micros()
            );
            assert!(!g.vxl_fxaa);
            let mut run = |pass, enabled| {
                g.vxl_fxaa = enabled;
                sample(&gpu, &camera, &terrain, &g, pass)
            };
            let off = run(1, false);
            let on = run(2, true);
            pixels(&camera, &off, &on, edges, lighting);
            if !(edges && lighting) {
                break;
            }
            assert!(
                run(3, true) == on,
                "on pixels changed across runs at {size:?}"
            );
            drop(on);
            assert!(
                run(4, false) == off,
                "off pixels changed across runs at {size:?}"
            );
        }
    }
}
