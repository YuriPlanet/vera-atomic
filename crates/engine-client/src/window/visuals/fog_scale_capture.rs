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
fn twenty_thousand_visible_entities_with_fog_gpu_profile() {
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
    let host = SessionHost::new(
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
    let mut visuals = SceneVisuals::load(config, &Practice, host.map().bounds()).unwrap();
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
    let terrain = host.terrain();
    assert_eq!(terrain.cells.len(), 128 * 128);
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
    assert_eq!(profile.sprite_counts.requested, COUNT);
    assert_eq!(profile.sprite_counts.opaque, 18_000);
    assert_eq!(profile.sprite_counts.transparent, 2_000);
    assert_eq!(profile.sprite_counts.omitted, 0);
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
        "scenario=fog-mixed-90-10\nadapter={}\nbackend={}\nresolution=1920x1080 zoom={}\nsamples={SAMPLES}\nterrain_cells={} fog_unexplored={} fog_explored={} fog_visible={}\nin_camera_unexplored={} in_camera_fog={} in_camera_visible={}\ndistinct_terrain_anchors={} nonoccupying_entities_overlap=true\nrequested={} opaque={} transparent={} omitted={} materials={}\ndraws={:?}\nwarm_p50_ms={:.3} warm_p95_ms={:.3} warm_max_ms={:.3}\nchanged_p50_ms={:.3} changed_p95_ms={:.3} changed_max_ms={:.3}\nchanged_fog_enqueue_p50_ms={:.3} changed_fog_enqueue_p95_ms={:.3}\nfade_cpu_p50_ms={:.3} fade_cpu_p95_ms={:.3}\npercentiles=nearest-rank\ntiming=CPU wall through completed submission; scene construction and readback excluded; changed alternates one cell and uploads the full texture; fog enqueue excludes GPU completion; fade is a separate 20k-sprite CPU pass\n",
        profile.adapter_name,
        profile.backend,
        camera.zoom,
        terrain.cells.len(),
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
    }
}
