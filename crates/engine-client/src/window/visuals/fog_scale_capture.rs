// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! An actual fog-enabled observer snapshot submitted through the GPU pipeline.
use super::*;
use crate::{geometry::FogRender, session::SessionHost};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_render_proto::fog::FogCell;
use engine_sim::{Command, HouseId, HouseSetup, Position};

const COUNT: usize = 20_000;
const SAMPLES: usize = 60;
const RULES: &str = "[FogOfWar]\nEnabled=yes\nShareAllianceVision=no\n\
[Entity:Unit]\nOccupiesCell=no\nVision.Radius=1\n\
[Entity:Ghost]\nOccupiesCell=no\nVision.Radius=1\n\
[Entity:Revealer]\nOccupiesCell=no\nVision.Radius=1\nEvents=Explore\n\
[Event:Explore]\nEvent=OnSpawn\nEffect=Eff_RevealArea(Self,20,0)\n";
const VISUALS: &str = "[Visual:Unit]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n\
[Visual:Ghost]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start=1\nAlpha=50%\n\
[Visual:Revealer]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n";

#[test]
#[ignore = "requires a GPU adapter; measures a fog-enabled 20,000-entity scene"]
fn gpu_twenty_thousand_visible_entities_with_fog_gpu_profile() {
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [1920.0, 1080.0],
    };
    let compiled = compile_ini("fog-scale.ini", RULES).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let ghost = compiled.symbols.template("Ghost").unwrap();
    let revealer = compiled.symbols.template("Revealer").unwrap();
    let config =
        VisualConfig::compile("visuals.ini", VISUALS, &compiled.rules, &compiled.symbols).unwrap();
    let map = StaticMap::from_cells(
        (-64..64)
            .flat_map(|y| {
                (-64..64).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let mut setup = Vec::with_capacity(COUNT);
    for i in 0..COUNT {
        let screen_x = 320.0 + (i % 200) as f32 * 6.0 - camera.size[0] / 2.0;
        let screen_y = 200.0 + (i / 200) as f32 * 6.0 - camera.size[1] / 2.0;
        let x = (screen_x / HALF_WIDTH + screen_y / HALF_HEIGHT) / 2.0;
        let y = (screen_y / HALF_HEIGHT - screen_x / HALF_WIDTH) / 2.0;
        // Ground spawns require cell centers; non-occupying units may share cells.
        let fixed = |n: f32| SimFixed::from_bits(((n.floor() as i64) << 32) + (1_i64 << 31));
        setup.push(Command::Spawn {
            template: if i == 1 {
                revealer
            } else if i % 10 == 0 {
                ghost
            } else {
                unit
            },
            house: HouseId(0),
            position: Position {
                x: fixed(x),
                y: fixed(y),
            },
        });
    }
    let mut host = SessionHost::new(
        map,
        compiled,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        setup,
    )
    .unwrap();
    let frame = host.snapshot_for(HouseId(0), None);
    assert_eq!(frame.entities.len(), COUNT);
    let anchors: BTreeSet<_> = frame
        .entities
        .iter()
        .map(|entity| (entity.x >> 32, entity.y >> 32))
        .collect();
    assert!(anchors.len() > 1 && anchors.len() < COUNT);
    let fog = frame.fog.as_ref().expect("enabled fog snapshot");
    let mut cell_counts = [0_usize; 3];
    for &cell in fog.cells.iter() {
        cell_counts[cell as usize] += 1;
    }
    assert!(
        cell_counts.iter().all(|&count| count > 0),
        "expected unexplored, fog and visible cells: {cell_counts:?}"
    );
    let mut in_camera = [0_usize; 3];
    for y in -64..64 {
        for x in -64..64 {
            let p = camera.screen(project(x as f32 + 0.5, y as f32 + 0.5, 0.0));
            if (0.0..camera.size[0]).contains(&p[0]) && (0.0..camera.size[1]).contains(&p[1]) {
                in_camera[fog.get(x, y) as usize] += 1;
            }
        }
    }
    assert!(
        in_camera.iter().all(|&count| count > 0),
        "all fog states must occur in camera: {in_camera:?}"
    );
    assert!(frame.entities.iter().all(|entity| {
        fog.get((entity.x >> 32) as i32, (entity.y >> 32) as i32) == FogCell::Visible
    }));
    let mut visuals = SceneVisuals::load(config.clone(), &Practice, host.map().bounds()).unwrap();
    visuals.update(&frame, &[], &[]).unwrap();
    assert_eq!(visuals.sprites.instances.len(), COUNT);
    assert!(
        visuals.sprites.instances.iter().all(|sprite| {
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
        }),
        "every measured sprite must be fully inside the viewport"
    );
    let mut fade_times = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let started = std::time::Instant::now();
        crate::sprite::apply_fog_fade_with_masks(&mut visuals.sprites, Some(fog), None, None);
        fade_times.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    fade_times.sort_by(f64::total_cmp);
    let diagnostic = std::env::var_os("VERA_M54_GPU_PROFILE").is_some();
    let terrain = host.terrain();
    assert_eq!(terrain.cells.len(), 128 * 128);
    let terrain_cells = terrain.cells.len();
    let index = TerrainIndex::new(terrain);
    let cached = StaticGeometry::new(terrain, &CacheStats::default());
    let mut geometry = geometry::build_with_sprites(
        &camera,
        &index,
        &cached,
        (&frame, &[], &visuals.sprites),
        &BTreeSet::new(),
        None,
        &[],
    );
    geometry.set_fog(Some(FogRender::new(fog.clone(), [0, 0, 0], 0.5)));
    let profile =
        pollster::block_on(profile_offscreen(&camera, &cached, &geometry, SAMPLES)).unwrap();
    let mut changed_view = fog.clone();
    let cells = std::sync::Arc::make_mut(&mut changed_view.cells);
    cells[0] = if cells[0] == 0 { 1 } else { 0 };
    let alternate = FogRender::new(changed_view, [0, 0, 0], 0.5);
    let changed = pollster::block_on(crate::gpu::profile_offscreen_fog_changes(
        &camera, &cached, &geometry, &alternate, SAMPLES,
    ))
    .unwrap();
    if diagnostic {
        if let Ok(expected) = std::env::var("VERA_M54_EXPECT_ADAPTER") {
            assert_eq!(profile.adapter_name, expected);
            assert_eq!(changed.adapter_name, expected);
        }
        assert_eq!(changed.adapter_name, profile.adapter_name);
        assert_eq!(profile.backend, "Vulkan");
        assert_eq!(changed.backend, "Vulkan");
    }
    let mut frontend = Vec::new();
    if diagnostic {
        let index = TerrainIndex::new(host.terrain());
        let cached = StaticGeometry::new(host.terrain(), &CacheStats::default());
        let mut assembled = SceneVisuals::load(config, &Practice, host.map().bounds()).unwrap();
        // One real no-op tick provides a genuine consecutive previous frame.
        // It and all setup are outside the measured frontend/GPU intervals.
        host.step(&[]).unwrap();
        let warm = host.snapshot_for(HouseId(0), Some(&frame));
        assert_eq!(warm.frame, frame.frame + 1);
        assert_eq!(warm.entities.len(), COUNT);
        assembled
            .update_with_terrain(&warm, &[], &[], Some(&index), Some(&host))
            .unwrap();
        assert_eq!(assembled.sprites.instances.len(), COUNT);
        assert_eq!(
            warm.fog.as_ref().unwrap().cells.as_ref(),
            fog.cells.as_ref()
        );
        let mut observed = warm;
        for _ in 0..SAMPLES {
            let started = std::time::Instant::now();
            host.snapshot_for_into(HouseId(0), Some(&frame), &mut observed);
            let snapshot = started.elapsed();
            assert_eq!(observed.frame, frame.frame + 1);
            assert_eq!(observed.entities.len(), COUNT);
            let started = std::time::Instant::now();
            assembled
                .update_with_terrain(&observed, &[], &[], Some(&index), Some(&host))
                .unwrap();
            let scene = started.elapsed();
            assert_eq!(assembled.sprites.instances.len(), COUNT);
            let started = std::time::Instant::now();
            crate::sprite::apply_fog_fade_with_masks(
                &mut assembled.sprites,
                observed.fog.as_ref(),
                None,
                None,
            );
            let fade = started.elapsed();
            let started = std::time::Instant::now();
            let mut draws = geometry::build_with_sprites(
                &camera,
                &index,
                &cached,
                (&observed, &[], &assembled.sprites),
                &BTreeSet::new(),
                None,
                &[],
            );
            draws.set_fog(Some(FogRender::new(
                observed.fog.clone().unwrap(),
                [0, 0, 0],
                0.5,
            )));
            std::hint::black_box(draws);
            frontend.push([snapshot, scene, fade, started.elapsed()]);
        }
    }
    assert_eq!(profile.sprite_counts.requested, COUNT);
    assert_eq!(profile.sprite_counts.opaque, 18_000);
    assert_eq!(profile.sprite_counts.transparent, 2_000);
    assert_eq!(profile.sprite_counts.omitted, 0);
    assert_eq!(profile.world_upload_bytes, COUNT * 84);
    assert_eq!(changed.world_upload_bytes, COUNT * 84);
    assert!(
        profile.draw_calls.terrain > 0
            && profile.draw_calls.opaque_sprites > 0
            && profile.draw_calls.transparent_sprites > 0
    );
    let mut times = profile
        .frame_times
        .iter()
        .map(|t| t.as_secs_f64() * 1000.0)
        .collect::<Vec<_>>();
    times.sort_by(f64::total_cmp);
    let mut changed_times = changed
        .frame_times
        .iter()
        .map(|t| t.as_secs_f64() * 1000.0)
        .collect::<Vec<_>>();
    changed_times.sort_by(f64::total_cmp);
    let mut update_times = changed
        .fog_update_times
        .iter()
        .map(|t| t.as_secs_f64() * 1000.0)
        .collect::<Vec<_>>();
    update_times.sort_by(f64::total_cmp);
    let report = format!(
        "scenario=fog-mixed-90-10\nadapter={}\nbackend={}\nresolution=1920x1080 zoom={}\nsamples={SAMPLES}\nterrain_cells={} fog_unexplored={} fog_explored={} fog_visible={}\nin_camera_unexplored={} in_camera_fog={} in_camera_visible={}\ndistinct_terrain_anchors={} nonoccupying_entities_overlap=true\nrequested={} opaque={} transparent={} omitted={} materials={}\nworld_sprite_upload_bytes={} changed_world_sprite_upload_bytes={}\ndraws={:?}\nwarm_p50_ms={:.3} warm_p95_ms={:.3} warm_max_ms={:.3}\nchanged_p50_ms={:.3} changed_p95_ms={:.3} changed_max_ms={:.3}\nchanged_fog_enqueue_p50_ms={:.3} changed_fog_enqueue_p95_ms={:.3}\nfade_cpu_p50_ms={:.3} fade_cpu_p95_ms={:.3}\npercentiles=nearest-rank\ntiming=CPU wall through completed submission; scene construction and readback excluded; changed alternates one cell and uploads the full texture; fog enqueue excludes GPU completion; fade is a separate 20k-sprite CPU pass\n",
        profile.adapter_name,
        profile.backend,
        camera.zoom,
        terrain_cells,
        cell_counts[0],
        cell_counts[1],
        cell_counts[2],
        in_camera[0],
        in_camera[1],
        in_camera[2],
        anchors.len(),
        profile.sprite_counts.requested,
        profile.sprite_counts.opaque,
        profile.sprite_counts.transparent,
        profile.sprite_counts.omitted,
        profile.sprite_counts.materials,
        profile.world_upload_bytes,
        changed.world_upload_bytes,
        profile.draw_calls,
        times[(SAMPLES * 50_usize).div_ceil(100) - 1],
        times[(SAMPLES * 95_usize).div_ceil(100) - 1],
        times[SAMPLES - 1],
        changed_times[(SAMPLES * 50_usize).div_ceil(100) - 1],
        changed_times[(SAMPLES * 95_usize).div_ceil(100) - 1],
        changed_times[SAMPLES - 1],
        update_times[(SAMPLES * 50_usize).div_ceil(100) - 1],
        update_times[(SAMPLES * 95_usize).div_ceil(100) - 1],
        fade_times[(SAMPLES * 50_usize).div_ceil(100) - 1],
        fade_times[(SAMPLES * 95_usize).div_ceil(100) - 1]
    );
    print!("{report}");
    if let Some(path) = std::env::var_os("VERA_TEST_ARTIFACT_DIR") {
        let dir = std::path::PathBuf::from(path);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("visible-20000-fog-mixed-profile.txt"), report).unwrap();
        let mut file = std::io::BufWriter::new(
            std::fs::File::create(dir.join("visible-20000-fog-mixed.ppm")).unwrap(),
        );
        file.write_all(b"P6\n1920 1080\n255\n").unwrap();
        for pixel in profile.rgba.as_chunks::<4>().0 {
            file.write_all(&pixel[..3]).unwrap();
        }
        if diagnostic {
            assert_eq!(frontend.len(), SAMPLES);
            assert_eq!(profile.segments.len(), SAMPLES);
            assert_eq!(changed.segments.len(), SAMPLES);
            std::fs::write(dir.join("visible-20000-fog-mixed.rgba"), &profile.rgba).unwrap();
            std::fs::write(
                dir.join("visible-20000-fog-mixed-changed.rgba"),
                &changed.rgba,
            )
            .unwrap();
            let mut csv = String::from(
                "sample,snapshot_ns,scene_ns,fade_ns,geometry_ns,stable_fog_ns,stable_dynamic_upload_ns,stable_sprite_prepare_ns,stable_encode_ns,stable_submit_ns,stable_wait_ns,stable_complete_ns,changed_fog_ns,changed_dynamic_upload_ns,changed_sprite_prepare_ns,changed_encode_ns,changed_submit_ns,changed_wait_ns,changed_complete_ns\n",
            );
            for (i, sample) in frontend.iter().enumerate() {
                let a = profile.segments[i];
                let b = changed.segments[i];
                writeln!(
                    csv,
                    "{i},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                    sample[0].as_nanos(),
                    sample[1].as_nanos(),
                    sample[2].as_nanos(),
                    sample[3].as_nanos(),
                    a.fog.as_nanos(),
                    a.dynamic_upload.as_nanos(),
                    a.sprite_prepare.as_nanos(),
                    a.encode.as_nanos(),
                    a.submit.as_nanos(),
                    a.wait.as_nanos(),
                    profile.frame_times[i].as_nanos(),
                    b.fog.as_nanos(),
                    b.dynamic_upload.as_nanos(),
                    b.sprite_prepare.as_nanos(),
                    b.encode.as_nanos(),
                    b.submit.as_nanos(),
                    b.wait.as_nanos(),
                    changed.frame_times[i].as_nanos()
                )
                .unwrap();
            }
            std::fs::write(dir.join("visible-20000-fog-segments.csv"), csv).unwrap();
            std::fs::write(dir.join("visible-20000-fog-segments-notes.txt"), "Frontend samples repeat the actual consecutive observer snapshot after one untimed no-op simulation step; SceneVisuals::update_with_terrain uses the real host and terrain index. The scene has 20000 synthetic SHP bodies, no retail shadows or debris. GPU samples retain the original fixture geometry; changed fog alternates a test-side one-cell mutation, uploading the full texture. Segments are CPU wall times, not GPU timestamp queries; sprite preparation includes batching and enqueued writes, submit is CPU enqueue, wait includes completion. Readback and one-time setup are excluded. Diagnostic timer overhead is included.\n").unwrap();
        }
    }
}
