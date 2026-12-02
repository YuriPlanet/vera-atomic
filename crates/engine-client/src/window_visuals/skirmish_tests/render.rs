// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    support::retail,
    window_outcome,
    window_visuals::{SceneVisuals, append_effects, append_meters, meter_colors},
};
use engine_client::{
    Camera,
    geometry::{self, CacheStats, StaticGeometry},
    gpu::profile_offscreen,
    project, project_cell,
    sidebar_render::{append_footprint, append_sidebar},
    sprite,
    visuals::VisualConfig,
};
use std::{
    io::{BufWriter, Write},
    path::Path,
};

fn write_ppm(path: &Path, rgba: &[u8]) {
    let [width, height] = SCREEN;
    let mut file = BufWriter::new(std::fs::File::create_new(path).unwrap());
    writeln!(file, "P6\n{width} {height}\n255").unwrap();
    for color in rgba.as_chunks::<4>().0 {
        file.write_all(&color[..3]).unwrap();
    }
    file.flush().unwrap();
}

fn assert_building_front(
    capture: &Checkpoint,
    camera: &Camera,
    terrain: &TerrainIndex,
    scene: &sprite::SpriteScene,
    rgba: &[u8],
) {
    let enemy_yard = capture
        .frame
        .entities
        .iter()
        .find(|entity| entity.house == OPPONENT.0 && entity.x >> 32 == 120 && entity.y >> 32 == 91)
        .unwrap();
    let item = scene
        .instances
        .iter()
        .find(|item| item.entity == enemy_yard.handle)
        .unwrap();
    let [x, y, z] = item.position;
    let [left, top] = camera.screen(project(x, y, z));
    let width = item.frame.width as usize;
    let pixels = rgba.as_chunks::<4>().0;
    let mut matches = 0;
    for (index, color) in item.frame.rgba().as_chunks::<4>().0.iter().enumerate() {
        let dx = item.frame.offset_x + (index % width) as i32;
        let dy = item.frame.offset_y + (index / width) as i32;
        if color[3] != 255 || !(-32..=32).contains(&dx) || !(16..=40).contains(&dy) {
            continue;
        }
        let sx = (left + dx as f32).round() as usize;
        let sy = (top + dy as f32).round() as usize;
        if sx >= SCREEN[0] as usize - 252 || sy >= SCREEN[1] as usize {
            continue;
        }
        let actual = pixels[sy * SCREEN[0] as usize + sx];
        if actual[..3]
            .iter()
            .zip(&color[..3])
            .all(|(a, b)| a.abs_diff(*b) <= 1)
            && sprite::pick(camera, terrain, scene, [sx as f32 + 0.5, sy as f32 + 0.5])
                == Some(item.entity)
        {
            matches += 1;
        }
    }
    println!("retail_yard_footprint_pixels_drawn_and_pickable={matches}");
    assert!(
        matches >= 80,
        "flat terrain clipped the lower face of the building"
    );
}

fn draw(
    host: &SessionHost,
    name: &str,
    capture: &Checkpoint,
    index: &TerrainIndex,
    terrain: &StaticGeometry,
    visuals: &mut SceneVisuals,
    log_dir: Option<&Path>,
) {
    let mut center = project_cell(116, 96, index.height(116, 96));
    center[0] += 65.0;
    let camera = Camera {
        center,
        zoom: 1.0,
        size: SCREEN.map(|v| v as f32),
    };
    let sample = std::time::Instant::now();
    let colors = meter_colors(host.rules());
    visuals
        .update(
            &capture.frame,
            &capture.frame.transient_fx.cues,
            &host.visual_alpha(),
        )
        .unwrap();
    let mut geometry = geometry::build_with_sprites(
        &camera,
        index,
        terrain,
        (&capture.frame, &[], &visuals.sprites),
        &capture.selection,
        None,
        &[],
    );
    append_effects(&mut geometry, visuals.effects(), capture.frame.frame);
    let meters = append_meters(
        &mut geometry,
        &camera,
        &capture.frame,
        &visuals.sprites,
        &colors,
        &capture.selection,
    );
    append_footprint(&mut geometry, &capture.preview);
    append_sidebar(&mut geometry, &camera, &capture.sidebar);
    window_outcome::append(&mut geometry, &camera, capture.outcome);
    let prepare_ms = sample.elapsed().as_secs_f64() * 1000.0;
    let mut profile =
        pollster::block_on(profile_offscreen(&camera, terrain, &geometry, 30)).unwrap();
    assert!(profile.draw_calls.terrain > 0);
    assert!(profile.draw_calls.opaque_sprites > 0);
    assert!(profile.draw_calls.dynamic > 0);
    if name == "placement" {
        assert!(profile.draw_calls.transparent_sprites > 0);
        if visuals.authored_sprites != 0 {
            assert_building_front(capture, &camera, index, &visuals.sprites, &profile.rgba);
        }
    }
    if name == "battle" {
        assert!(profile.draw_calls.effects > 0);
    }
    profile.frame_times.sort_unstable();
    let millis = |index: usize| profile.frame_times[index].as_secs_f64() * 1000.0;
    println!(
        "capture={name} frame={} adapter={} backend={} sprites={} meters={meters} draws={:?} prepare_cold_ms={prepare_ms:.3} complete_ms_median={:.3} complete_ms_p95={:.3} complete_ms_max={:.3}",
        capture.frame.frame,
        profile.adapter_name,
        profile.backend,
        visuals.sprites.instances.len(),
        profile.draw_calls,
        millis(15),
        millis(28),
        millis(29)
    );
    if let Some(directory) = log_dir {
        write_ppm(&directory.join(format!("{name}.ppm")), &profile.rgba);
    }
}

#[test]
#[ignore = "requires the local, existing retail YR assets and a GPU adapter"]
fn retail_anytown_complete_match_with_gpu_profile() {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT"));
    let log_dir = std::env::var_os("VERA_SKIRMISH_ARTIFACT_DIR").map(PathBuf::from);
    let (loaded, art) =
        retail::load_retail_map_with_art(&root, "multimd.mix", "XMP03T4.MAP").unwrap();
    assert_eq!(loaded.map.fingerprint(), 0x09ac8cea222741b15);
    let Match {
        host,
        replay,
        placement,
        battle,
        victory,
    } = play(loaded.map);
    if let Some(directory) = &log_dir {
        replay
            .write_file(directory.join("anytown-v28.vareplay"))
            .unwrap();
    }
    let config = VisualConfig::compile(
        "anytown/visuals.ini",
        &std::fs::read_to_string(fixture("visuals.ini")).unwrap(),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let mut visuals = SceneVisuals::load(config, art.source(), host.map().bounds()).unwrap();
    let stats = CacheStats::default();
    let terrain = StaticGeometry::with_art(host.terrain(), &art.terrain, &stats).unwrap();
    let index = TerrainIndex::with_art(host.terrain(), &art.terrain).unwrap();
    for (name, checkpoint) in [
        ("placement", &placement),
        ("battle", &battle),
        ("victory", &victory),
    ] {
        draw(
            &host,
            name,
            checkpoint,
            &index,
            &terrain,
            &mut visuals,
            log_dir.as_deref(),
        );
        assert_eq!(visuals.authored_sprites, checkpoint.frame.entities.len());
    }
    assert_eq!(stats.builds(), 1);
}

#[test]
#[ignore = "requires a GPU adapter for repository-owned illustrative geometry"]
fn anytown_synthetic_effect_image() {
    let Match {
        host, placement, ..
    } = play(flat_map());
    let log_dir = std::env::var_os("VERA_SKIRMISH_SYNTHETIC_DIR").map(PathBuf::from);
    let terrain = StaticGeometry::new(host.terrain(), &CacheStats::default());
    let index = TerrainIndex::new(host.terrain());
    let mut visuals = SceneVisuals::new(host.map().bounds());
    draw(
        &host,
        "placement",
        &placement,
        &index,
        &terrain,
        &mut visuals,
        log_dir.as_deref(),
    );
}
