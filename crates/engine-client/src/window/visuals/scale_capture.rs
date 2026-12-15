// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Opt-in real GPU submission benchmark with all primary sprites inside the viewport.
use super::{
    SceneVisuals,
    runtime_tests::{Practice, entity, packet},
};
use crate::{
    Camera, HALF_HEIGHT, HALF_WIDTH,
    geometry::{self, CacheStats, StaticGeometry},
    gpu::profile_offscreen,
    project,
    terrain::TerrainIndex,
    visuals::VisualConfig,
};
use engine_render_proto::TerrainPacket;
use engine_schema::compile_ini;
use std::{collections::BTreeSet, fmt::Write as _, io::Write as _};

#[path = "fog_scale_capture.rs"]
mod fog;
#[path = "fx_scale_capture.rs"]
mod fx_scale;
#[path = "terrain_scale_capture.rs"]
mod terrain_scale;

#[test]
#[ignore = "requires a GPU adapter; measures a 20,000-entity on-screen scene"]
fn gpu_twenty_thousand_visible_entities_gpu_profile() {
    measure("opaque", false, false);
    measure("mixed-90-10", true, false);
    measure("opaque-pips", false, true);
    measure("opaque-health", false, false);
}

#[path = "particle_scale_capture.rs"]
mod particle_scale;
const COUNT: usize = 20_000;
fn grid(template: u32, ghost: u32, mixed: bool) -> (Camera, Vec<engine_render_proto::Entity>) {
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [1920.0, 1080.0],
    };
    let mut entities = Vec::with_capacity(COUNT);
    for i in 0..COUNT {
        let screen_x = 64.0 + (i % 200) as f32 * 9.0 - camera.size[0] / 2.0;
        let screen_y = 44.0 + (i / 200) as f32 * 10.0 - camera.size[1] / 2.0;
        let x = (screen_x / HALF_WIDTH + screen_y / HALF_HEIGHT) / 2.0;
        let y = (screen_y / HALF_HEIGHT - screen_x / HALF_WIDTH) / 2.0;
        entities.push(entity(
            i as u64 + 1,
            if mixed && i % 10 == 0 {
                ghost
            } else {
                template
            },
            (f64::from(x) * 4_294_967_296.0) as i64,
            (f64::from(y) * 4_294_967_296.0) as i64,
        ));
    }
    (camera, entities)
}
fn measure(label: &str, mixed: bool, pips: bool) {
    const SAMPLES: usize = 60;
    let rules = compile_ini("rules.ini", "[Entity:Unit]\n[Entity:Ghost]\n").unwrap();
    let config = VisualConfig::compile("visuals.ini", "[Visual:Unit]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n[Visual:Ghost]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start=1\nAlpha=50%\n", &rules.rules, &rules.symbols).unwrap();
    let template = rules.symbols.template("Unit").unwrap().0;
    let ghost = rules.symbols.template("Ghost").unwrap().0;
    let (camera, entities) = grid(template, ghost, mixed);
    let frame = packet(0, &entities);
    let mut visuals = SceneVisuals::load(config, &Practice, None).unwrap();
    visuals.update(&frame, &[], &[]).unwrap();
    assert_eq!(visuals.sprites.instances.len(), COUNT);
    assert!(visuals.sprites.instances.iter().all(|sprite| {
        let p = camera.screen(project(
            sprite.position[0],
            sprite.position[1],
            sprite.position[2],
        ));
        let left = p[0] + sprite.frame.offset_x as f32;
        let top = p[1] + sprite.frame.offset_y as f32;
        sprite.primary
            && left >= 0.0
            && top >= 0.0
            && left + sprite.frame.width as f32 <= camera.size[0]
            && top + sprite.frame.height as f32 <= camera.size[1]
    }));
    let terrain = TerrainPacket::default();
    let index = TerrainIndex::new(&terrain);
    let cached = StaticGeometry::new(&terrain, &CacheStats::default());
    let mut geometry = geometry::build_with_sprites(
        &camera,
        &index,
        &cached,
        (&frame, &[], &visuals.sprites),
        &BTreeSet::new(),
        None,
        &[],
    );
    let health = label == "opaque-health";
    if pips || health {
        super::gauges::append_scale_pips(&mut geometry, health);
    }
    let profile =
        pollster::block_on(profile_offscreen(&camera, &cached, &geometry, SAMPLES)).unwrap();
    assert_eq!(profile.sprite_counts.requested, COUNT);
    assert_eq!(
        profile.draw_calls.textures,
        if pips { 2 } else { usize::from(health) }
    );
    assert_eq!(
        profile.sprite_counts.opaque,
        if mixed { 18_000 } else { COUNT }
    );
    assert_eq!(
        profile.sprite_counts.transparent,
        if mixed { 2_000 } else { 0 }
    );
    assert_eq!(profile.sprite_counts.omitted, 0);
    assert_eq!(profile.sprite_counts.materials, if mixed { 2 } else { 1 });
    assert!(profile.draw_calls.opaque_sprites > 0);
    let mut times = profile
        .frame_times
        .iter()
        .map(|t| t.as_secs_f64() * 1000.0)
        .collect::<Vec<_>>();
    times.sort_by(f64::total_cmp);
    let report = format!(
        "scenario={label}\nadapter={}\nbackend={}\nresolution=1920x1080\nsamples={SAMPLES}\nrequested={} opaque={} transparent={} omitted={} materials={}\ndraws={:?}\np50_ms={:.3} p95_ms={:.3} max_ms={:.3}\npercentiles=nearest-rank\ntiming=CPU wall through completed submission; scene construction and readback excluded\n",
        profile.adapter_name,
        profile.backend,
        profile.sprite_counts.requested,
        profile.sprite_counts.opaque,
        profile.sprite_counts.transparent,
        profile.sprite_counts.omitted,
        profile.sprite_counts.materials,
        profile.draw_calls,
        times[(SAMPLES * 50_usize).div_ceil(100) - 1],
        times[(SAMPLES * 95_usize).div_ceil(100) - 1],
        times[SAMPLES - 1]
    );
    print!("{report}");
    if !profile.segments.is_empty() {
        let median = |mut values: Vec<std::time::Duration>| {
            values.sort_unstable();
            values[(values.len() - 1) / 2].as_secs_f64() * 1000.
        };
        println!(
            "cpu_median_ms prepare={:.3} encode={:.3} submit={:.3} wait={:.3}",
            median(profile.segments.iter().map(|s| s.sprite_prepare).collect()),
            median(profile.segments.iter().map(|s| s.encode).collect()),
            median(profile.segments.iter().map(|s| s.submit).collect()),
            median(profile.segments.iter().map(|s| s.wait).collect())
        );
    }
    if let Some(path) = std::env::var_os("VERA_TEST_ARTIFACT_DIR") {
        let dir = std::path::PathBuf::from(path);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("visible-20000-{label}-profile.txt")),
            report,
        )
        .unwrap();
        let mut file = std::io::BufWriter::new(
            std::fs::File::create(dir.join(format!("visible-20000-{label}.ppm"))).unwrap(),
        );
        let mut header = String::new();
        write!(header, "P6\n1920 1080\n255\n").unwrap();
        file.write_all(header.as_bytes()).unwrap();
        for pixel in profile.rgba.as_chunks::<4>().0 {
            file.write_all(&pixel[..3]).unwrap();
        }
    }
}
