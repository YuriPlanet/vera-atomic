// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compare an identical 20k scene with cycling water and authored decals.
use super::*;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_render_proto::{
    Cell, Handle, Layer,
    fx::{Cue, CueKind, Point, Pose},
    terrain_art::{TerrainArt, TileImage},
};

fn bounds(min: i32, max: i32) -> Option<engine_map::CellBounds> {
    let cell = TerrainCell {
        height: 0,
        ramp: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    StaticMap::from_cells(vec![
        (CellCoord { x: min, y: min }, cell),
        (CellCoord { x: max, y: max }, cell),
    ])
    .unwrap()
    .bounds()
}

#[test]
#[ignore = "requires a GPU adapter; profiles cycling water and SHP decals"]
fn gpu_twenty_thousand_water_and_smudges_gpu_ab() {
    measure_water_and_smudges("all-water", false);
    measure_water_and_smudges("mixed-25-percent-water", true);
}

fn measure_water_and_smudges(terrain_case: &str, mixed: bool) {
    const COUNT: usize = 20_000;
    const MARKS: usize = 128;
    const SAMPLES: usize = 60;
    let rules = compile_ini("scale", "[Entity:Unit]\n").unwrap();
    let template = rules.symbols.template("Unit").unwrap().0;
    let config = VisualConfig::compile(
        "scale-visuals",
        "[Visual:Unit]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nSmudge.Art=Mark\nSmudge.Trigger=EntityDestroyed\nSmudge.Ticks=600\nSmudge.Width=2\nSmudge.Height=2\n[SmudgeVisual:Mark]\nImages=practice.shp\nPalette=practice.pal\nAnchor=5,5\n",
        &rules.rules,
        &rules.symbols,
    ).unwrap();
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [1920.0, 1080.0],
    };
    let cells: Vec<_> = (-64..64)
        .flat_map(|y| {
            (-64..64).map(move |x| Cell {
                x,
                y,
                height: 0,
                blocked: false,
            })
        })
        .collect();
    let terrain = TerrainPacket { cells };
    let mut palette = vec![0; 1024];
    for i in 0..7 {
        palette[(240 + i) * 4..(241 + i) * 4].copy_from_slice(&[(i * 30) as u8, 40, 180, 255]);
    }
    let indices: Vec<_> = (0..1800).map(|i| 240 + (i % 7) as u8).collect();
    let rgba: Vec<_> = indices
        .iter()
        .flat_map(|i| {
            palette[usize::from(*i) * 4..usize::from(*i) * 4 + 4]
                .iter()
                .copied()
        })
        .collect();
    let art = TerrainArt {
        palette: Some(palette),
        cells: (0..terrain.cells.len())
            .map(|i| u32::from(mixed && i % 4 != 0))
            .collect(),
        tiles: vec![
            TileImage {
                indices: Some(engine_render_proto::terrain_art::SurfaceIndices {
                    palette_row: 0,
                    kind: engine_render_proto::terrain_art::SurfaceKind::Water,
                    pixels: indices,
                }),
                rgba,
                depth: vec![15; 1800],
                ramp: None,
                width: 60,
                height: 30,
                offset_x: 0,
                offset_y: 0,
            },
            TileImage {
                indices: None,
                rgba: [28, 100, 42, 255].repeat(1800),
                depth: vec![15; 1800],
                ramp: None,
                width: 60,
                height: 30,
                offset_x: 0,
                offset_y: 0,
            },
        ],
    };
    let index = TerrainIndex::with_art(&terrain, &art).unwrap();
    let cached = StaticGeometry::with_art(&terrain, &art, &CacheStats::default()).unwrap();
    let entities: Vec<_> = (0..COUNT)
        .map(|i| {
            let sx = 64.0 + (i % 200) as f32 * 9.0 - camera.size[0] / 2.0;
            let sy = 44.0 + (i / 200) as f32 * 10.0 - camera.size[1] / 2.0;
            let x = (sx / HALF_WIDTH + sy / HALF_HEIGHT) / 2.0;
            let y = (sy / HALF_HEIGHT - sx / HALF_WIDTH) / 2.0;
            entity(
                i as u64 + 1,
                template,
                (f64::from(x) * 4_294_967_296.0) as i64,
                (f64::from(y) * 4_294_967_296.0) as i64,
            )
        })
        .collect();
    let frame = packet(10, &entities);
    let cues: Vec<_> = (0..MARKS)
        .map(|i| {
            let point = Point {
                x: (((i % 16) as i64 - 8) << 32) + (1_i64 << 31),
                y: (((i / 16) as i64 - 4) << 32) + (1_i64 << 31),
                z: 0,
            };
            Cue {
                frame: 0,
                sequence: i as u32,
                kind: CueKind::EntityDestroyed {
                    contact_source: None,
                    ability: None,
                    entity: Handle(i as u64 + 100_000),
                    template,
                    pose: Some(Pose {
                        position: point,
                        layer: Layer::Ground,
                        surface_id: 0,
                    }),
                    warhead: None,
                },
            }
        })
        .collect();
    let mut baseline = SceneVisuals::load(config.clone(), &Practice, bounds(-64, 63)).unwrap();
    let mut enabled = SceneVisuals::load(config, &Practice, bounds(-64, 63)).unwrap();
    baseline
        .update_with_terrain(&frame, &[], &[], Some(&index), None)
        .unwrap();
    enabled
        .update_with_terrain(&frame, &cues, &[], Some(&index), None)
        .unwrap();
    assert_eq!(baseline.sprites.instances.len(), COUNT);
    assert_eq!(enabled.sprites.instances.len(), COUNT + MARKS);
    assert_eq!(
        enabled
            .sprites
            .instances
            .iter()
            .filter(|s| !s.primary)
            .count(),
        MARKS
    );
    let selected = BTreeSet::new();
    if mixed {
        let fx=VisualConfig::compile("scale-animations","[Visual:Unit]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n[Animation:Strip]\nImage=practice.shp\nPalette=practice.pal\nAnchor=5,5\nFrames=12\nTicksPerFrame=1\nLoopEnd=3\nLoopCount=5\n[AnimationBinding:Death]\nSubject=Unit\nTrigger=EntityDestroyed\nAnimList=Strip\n",&rules.rules,&rules.symbols).unwrap();
        let mut animated = SceneVisuals::load(fx, &Practice, bounds(-64, 63)).unwrap();
        let mut peak = 0;
        for tick in 0..=10 {
            let sample = packet(tick, &entities);
            let mut batch = Vec::new();
            if tick == 0 {
                batch.clone_from(&cues);
            }
            let dropped = animated
                .update_with_terrain(&sample, &batch, &[], Some(&index), None)
                .unwrap();
            assert_eq!(dropped, 0);
            peak = peak.max(animated.sprites.instances.len());
        }
        assert_eq!(peak, COUNT + MARKS);
        let mut base_pixels = None;
        for (label, scene) in [("off", &baseline), ("on", &animated)] {
            let geo = geometry::build_with_sprites(
                &camera,
                &index,
                &cached,
                (&frame, &[], &scene.sprites),
                &selected,
                None,
                &[],
            );
            let data = pollster::block_on(crate::gpu::profile_offscreen_cycle(
                &camera, &cached, &geo, SAMPLES, false,
            ))
            .unwrap();
            let mut times: Vec<_> = data
                .frame_times
                .iter()
                .map(|t| t.as_secs_f64() * 1000.)
                .collect();
            times.sort_by(f64::total_cmp);
            assert_eq!(data.sprite_counts.omitted, 0);
            println!(
                "strip={label} adapter={} peak={} drops={} draws={:?} p50_ms={:.3} p95_ms={:.3}",
                data.adapter_name,
                scene.sprites.instances.len(),
                data.sprite_counts.omitted,
                data.draw_calls,
                times[29],
                times[56]
            );
            if let Some(pixels) = base_pixels.take() {
                assert_ne!(data.rgba, pixels);
            } else {
                base_pixels = Some(data.rgba);
            }
        }
    }
    let a = geometry::build_with_sprites(
        &camera,
        &index,
        &cached,
        (&frame, &[], &baseline.sprites),
        &selected,
        None,
        &[],
    );
    let b = geometry::build_with_sprites(
        &camera,
        &index,
        &cached,
        (&frame, &[], &enabled.sprites),
        &selected,
        None,
        &[],
    );
    let profile = |geo, active| {
        pollster::block_on(crate::gpu::profile_offscreen_cycle(
            &camera, &cached, geo, SAMPLES, active,
        ))
        .unwrap()
    };
    // Alternate the full comparison, then isolate the two enabled paths.
    let before = profile(&a, false);
    let after = profile(&b, true);
    let after_repeat = profile(&b, true);
    let before_repeat = profile(&a, false);
    let water_only = profile(&a, true);
    let smudges_only = profile(&b, false);
    let mut lit_terrain = StaticGeometry::with_art(&terrain, &art, &CacheStats::default()).unwrap();
    let lighting = crate::lighting::Lighting {
        rgb: [1.0, 0.8, 0.68],
        ..Default::default()
    };
    lit_terrain.relight(&terrain, lighting, &crate::lighting::LightGrid::default());
    let mut lit_sprites = baseline.sprites.clone();
    for item in &mut lit_sprites.instances {
        item.lighting = [1.0, 0.8, 0.68, 1.0];
    }
    let lit_geo = geometry::build_with_sprites(
        &camera,
        &index,
        &lit_terrain,
        (&frame, &[], &lit_sprites),
        &selected,
        None,
        &[],
    );
    let colored = pollster::block_on(crate::gpu::profile_offscreen_cycle(
        &camera,
        &lit_terrain,
        &lit_geo,
        SAMPLES,
        false,
    ))
    .unwrap();
    assert_ne!(
        before.rgba, colored.rgba,
        "colored lighting must affect the frame"
    );
    assert_ne!(
        before.rgba, after.rgba,
        "enabled visual paths must affect pixels"
    );
    let adapter = before.adapter_name.clone();
    let backend = before.backend.clone();
    for (name, marks, result) in [
        ("disabled-a1", 0, before),
        ("cycling-and-smudges-b1", MARKS, after),
        ("cycling-and-smudges-b2", MARKS, after_repeat),
        ("disabled-a2", 0, before_repeat),
        ("cycling-only", 0, water_only),
        ("smudges-only", MARKS, smudges_only),
        ("colored-lighting", 0, colored),
    ] {
        assert_eq!(result.adapter_name, adapter);
        assert_eq!(result.backend, backend);
        assert_eq!(result.draw_calls.terrain, 1);
        assert_eq!(result.sprite_counts.omitted, 0);
        assert_eq!(result.sprite_counts.requested, COUNT + marks);
        let mut times: Vec<_> = result
            .frame_times
            .iter()
            .map(|t| t.as_secs_f64() * 1000.0)
            .collect();
        times.sort_by(f64::total_cmp);
        println!(
            "terrain_case={terrain_case} scenario={name} adapter={} backend={} resolution=1920x1080 samples={SAMPLES} terrain_cells={} water_tiles={} primary={COUNT} smudges={} requested={} omitted={} draws={:?} p50_ms={:.3} p95_ms={:.3} max_ms={:.3}",
            result.adapter_name,
            result.backend,
            terrain.cells.len(),
            if mixed {
                terrain.cells.len() / 4
            } else {
                terrain.cells.len()
            },
            marks,
            result.sprite_counts.requested,
            result.sprite_counts.omitted,
            result.draw_calls,
            times[29],
            times[56],
            times[59]
        );
    }
}

#[test]
#[ignore = "requires installed retail assets and a GPU adapter"]
fn retail_smudge_body_frames_draw_in_each_theater() {
    let root =
        std::path::PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT"));
    let sources = crate::app::retail::open_visual_sources(&root).unwrap();
    let rules = compile_ini("retail-smudge", "[Entity:Unit]\n").unwrap();
    let template = rules.symbols.template("Unit").unwrap().0;
    let camera = Camera {
        center: project(0.5, 0.5, 0.0),
        zoom: 1.0,
        size: [160.0, 100.0],
    };
    let terrain = TerrainPacket {
        cells: (0..2)
            .flat_map(|y| {
                (0..2).map(move |x| Cell {
                    x,
                    y,
                    height: 0,
                    blocked: false,
                })
            })
            .collect(),
    };
    let index = TerrainIndex::new(&terrain);
    let cached = StaticGeometry::new(&terrain, &CacheStats::default());
    let frame = packet(10, &[]);
    let selected = BTreeSet::new();
    let empty = crate::sprite::SpriteScene::default();
    let base = geometry::build_with_sprites(
        &camera,
        &index,
        &cached,
        (&frame, &[], &empty),
        &selected,
        None,
        &[],
    );
    let base = pollster::block_on(crate::gpu::render_offscreen(&camera, &cached, &base)).unwrap();
    for ext in ["tem", "sno", "urb", "ubn", "des", "lun"] {
        for name in ["crater01", "crater02", "burnt01", "burnt02"] {
            let text = format!(
                "[Visual:Unit]\nKind=SHP\nImage={name}.{ext}\nPalette=iso{ext}.pal\nSmudge.Art=Mark\nSmudge.Trigger=EntityDestroyed\nSmudge.Ticks=600\nSmudge.Width=2\nSmudge.Height=2\n[SmudgeVisual:Mark]\nImages={name}.{ext}\nPalette=iso{ext}.pal\nAnchor=60,60\n"
            );
            let config =
                VisualConfig::compile("retail-smudge-visual", &text, &rules.rules, &rules.symbols)
                    .unwrap();
            let mut visual = SceneVisuals::load(config, &sources, bounds(0, 1)).unwrap();
            let point = Point {
                x: 1_i64 << 31,
                y: 1_i64 << 31,
                z: 0,
            };
            let cue = Cue {
                frame: 0,
                sequence: 0,
                kind: CueKind::EntityDestroyed {
                    contact_source: None,
                    ability: None,
                    entity: Handle(1),
                    template,
                    pose: Some(Pose {
                        position: point,
                        layer: Layer::Ground,
                        surface_id: 0,
                    }),
                    warhead: None,
                },
            };
            visual
                .update_with_terrain(&frame, &[cue], &[], Some(&index), None)
                .unwrap();
            assert_eq!(visual.sprites.instances.len(), 1, "{name}.{ext}");
            let geo = geometry::build_with_sprites(
                &camera,
                &index,
                &cached,
                (&frame, &[], &visual.sprites),
                &selected,
                None,
                &[],
            );
            let pixels =
                pollster::block_on(crate::gpu::render_offscreen(&camera, &cached, &geo)).unwrap();
            let changed = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .zip(base.as_chunks::<4>().0.iter())
                .filter(|(a, b)| a != b)
                .count();
            assert!(
                changed >= 100,
                "{name}.{ext} lost most of its GPU pixels: {changed}"
            );
            println!(
                "asset={name}.{ext} palette=iso{ext}.pal frame=0 anchor=60,60 footprint=2x2 changed_pixels={changed}"
            );
        }
    }
}

#[test]
fn skirmish_pack_actual_combat_cues_use_smudge_bindings() {
    use crate::session::SessionHost;
    use engine_schema::{RuleSources, compile_layers};
    use engine_sim::{Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, ScopeTarget};

    let pack = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    for (attacker, projectile, target, require_destroyed) in [
        ("MTNK", "105mm_Projectile", "HTNK", false),
        ("HTNK", "120mm_Projectile", "MTNK", false),
        ("FV", "HoverMissile_Projectile", "MTNK", false),
        ("HTK", "Combat_FlakGroundShell", "MTNK", false),
        ("MTNK", "105mm_Projectile", "GAPOWR", true),
        ("MTNK", "105mm_Projectile", "HTNK", true),
    ] {
        let sources = RuleSources::read(&pack.join("rules.ini")).unwrap();
        let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
        let text = crate::visuals::VisualConfig::read(pack.join("visuals.ini")).unwrap();
        let config = VisualConfig::compile(
            "skirmish-pack/visuals.ini",
            &text,
            &compiled.rules,
            &compiled.symbols,
        )
        .unwrap();
        let projectile_id = compiled.symbols.template(projectile).unwrap().0;
        let target_id = compiled.symbols.template(target).unwrap().0;
        let attacker_id = compiled.symbols.template(attacker).unwrap().0;
        let cell = TerrainCell {
            height: 0,
            ramp: 0,
            blocked: false,
            edges: 15,
            land_type: 0,
        };
        let map = StaticMap::from_cells(
            (0..32)
                .flat_map(|y| (0..32).map(move |x| (CellCoord { x, y }, cell)))
                .collect(),
        )
        .unwrap();
        // Install the target through real map placement. A spawned blueprint
        // is not a building, even if its counters are edited afterwards.
        let spawn = |name: &str, house: u32, x| InitialEntitySpawn {
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(house),
            cell: CellCoord { x, y: 10 },
            surface_id: 0,
            facing: 0,
            health_override: None,
        };
        let scene = InitialScene {
            spawns: vec![spawn(attacker, 0, 10), spawn(target, 1, 14)],
            ..Default::default()
        };
        let mut host = SessionHost::new_shared_with_scene(
            std::sync::Arc::new(map),
            compiled,
            vec![
                HouseSetup {
                    side: 0,
                    alliance: 0,
                },
                HouseSetup {
                    side: 5,
                    alliance: 1,
                },
            ],
            scene,
            Vec::new(),
        )
        .unwrap();
        host.enable_presentation();
        // Placed power plants are legal direct targets, exempt from auto-acquisition.
        let attack = (target == "GAPOWR").then(|| {
            let owned = |house| {
                host.sim()
                    .entities()
                    .find(|&e| host.sim().owner(e) == Some(HouseId(house)))
                    .unwrap()
            };
            let shooter = owned(0);
            let plant = owned(1);
            let object = ScopeTarget::Entity(plant);
            assert_eq!(host.sim().is_blueprint_pending(plant), Some(false));
            host.step(&[Command::AddCounter {
                target: object,
                counter: host.symbols().counter("Structure_Placed").unwrap(),
                delta: 1,
            }])
            .unwrap();
            assert!(
                host.sim()
                    .has_tag(object, host.symbols().tag("Terrain_PassiveTarget").unwrap())
            );
            assert!(
                host.sim()
                    .has_tag(object, host.symbols().tag("Combat_Unit").unwrap())
            );
            Command::Attack {
                house: HouseId(0),
                entities: vec![shooter],
                target: plant,
            }
        });
        let mut impact = false;
        let mut destroyed = false;
        for tick in 0..1200 {
            host.step(if tick == 0 { attack.as_slice() } else { &[] })
                .unwrap();
            let snapshot = host.snapshot();
            for cue in snapshot.transient_fx.cues {
                match cue.kind {
                    CueKind::ProjectileArrived { template, .. } if template == projectile_id => {
                        assert!(config.smudge(&cue.kind).is_some());
                        impact = true;
                    }
                    CueKind::EntityDestroyed { template, .. }
                        if template == target_id
                            || (target != "GAPOWR" && template == attacker_id) =>
                    {
                        assert!(config.smudge(&cue.kind).is_some());
                        destroyed = true;
                    }
                    _ => {}
                }
            }
            if impact && (!require_destroyed || destroyed) {
                break;
            }
        }
        assert!(
            impact,
            "{attacker} did not produce {projectile} arrival versus {target}"
        );
        assert!(
            !require_destroyed || destroyed,
            "{attacker} versus {target} produced no expected destruction"
        );
    }
}

#[test]
#[ignore = "requires installed retail assets"]
fn retail_anytown_overlay_inventory() {
    let root =
        std::path::PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT"));
    let map = crate::app::retail::load_retail_map(&root, "multimd.mix", "XMP03T4.MAP").unwrap();
    let mut counts = std::collections::BTreeMap::new();
    for row in &map.objects.overlays {
        let key = (
            row.id,
            row.name.as_deref().unwrap_or("unknown"),
            row.wall,
            row.tiberium,
            row.crate_type,
        );
        *counts.entry(key).or_insert(0_usize) += 1;
    }
    for (key, count) in counts {
        println!("{key:?} count={count}");
    }
    let source = crate::app::retail::open_visual_sources(&root).unwrap();
    use engine_schema::{RuleSources, compile_layers};
    let pack = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let config = VisualConfig::compile_for_theater(
        "visuals.ini",
        &VisualConfig::read(pack.join("visuals.ini")).unwrap(),
        &compiled.rules,
        &compiled.symbols,
        Some("TEMPERATE"),
    )
    .unwrap();
    let mut assets = crate::visuals::VisualAssets::load(
        &config,
        &source,
        crate::visuals::AssetLimits::default(),
    )
    .unwrap();
    for name in ["CAFNCB", "CAFNCW", "CAKRMW"] {
        let template = compiled.symbols.template(name).unwrap().0;
        let wall = entity(1, template, 0, 0);
        assert!(
            assets
                .resolve_map_overlay(&config, name, 0)
                .unwrap()
                .is_none()
        );
        let records: Vec<_> = map
            .objects
            .overlays
            .iter()
            .filter(|row| {
                row.name
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
                    && row.entity_selected.is_none()
                    && !row.tiberium
            })
            .collect();
        assert!(
            !records.is_empty(),
            "{name} not present in playable Anytown"
        );
        let frames: BTreeSet<_> = records.iter().map(|row| row.data.unwrap_or(0)).collect();
        for &frame in &frames {
            let sprite = assets
                .resolve_frame(
                    &config,
                    &wall,
                    crate::visuals::VisualPose::Connectivity {
                        index: u32::from(frame),
                    },
                )
                .unwrap();
            assert!(
                sprite
                    .frame
                    .rgba()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[3] > 0),
                "{name} frame {frame} is empty"
            );
        }
        println!(
            "overlay={name} playable={} dynamic=true frames={frames:?} validated=nonempty",
            records.len()
        );
    }
}
