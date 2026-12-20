// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::visuals::config::ShpDepthMode;

#[test]
#[ignore = "requires installed retail YR assets in VERA_ASSET_ROOT"]
fn retail_skirmish_pack_loads_retail_visuals_when_assets_available() {
    let root = std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT");
    let compiled = skirmish_pack();
    let text = &VisualConfig::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/scenarios/skirmish-pack/visuals.ini"
    ))
    .unwrap();
    let source = crate::app::retail::open_visual_sources(std::path::Path::new(&root)).unwrap();
    let raw = engine_assets::ArchiveSource::read(&source, "nukedie.shp", 8000000)
        .unwrap()
        .unwrap();
    assert_eq!(&raw[..8], &[0, 0, 60, 0, 60, 0, 60, 0]);
    for theater in ["TEMPERATE", "SNOW", "URBAN", "NEWURBAN", "DESERT", "LUNAR"] {
        let config = VisualConfig::compile_for_theater(
            "visuals.ini",
            text,
            &compiled.rules,
            &compiled.symbols,
            Some(theater),
        )
        .unwrap();
        let mut assets = VisualAssets::load(&config, &source, AssetLimits::default())
            .unwrap_or_else(|error| panic!("{theater}: {error}"));
        #[cfg(feature = "window")]
        bindings::check_materials(&config, &mut assets, theater);
        assets.check_projection_assets(&config, &source, theater);
        for (art, index) in config.overlay_frames() {
            assert!(
                assets.overlay_frame(art, index).is_some(),
                "{theater} missing {art:?} frame {index}"
            );
        }
        let registry = include_str!("../../../../../../docs/reference/m10-2-garrisons.csv");
        let mut count = 0;
        for line in registry.lines().skip(1) {
            let fields: Vec<_> = line.split(',').collect();
            if !fields[4].split('|').any(|value| value == theater) {
                continue;
            }
            let name = fields[0];
            let id = compiled.symbols.template(name).unwrap();
            let unit = entity(id.0, false);
            let pose = VisualPose::Idle { elapsed_frames: 0 };
            let body = assets.resolve_frame(&config, &unit, pose).unwrap();
            assert!(
                body.frame
                    .rgba()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[3] != 0),
                "{name} {theater}"
            );
            for key in ["DamagedBody", "Occupied"] {
                let idx = config
                    .layers(id.0)
                    .iter()
                    .position(|l| l.name == key)
                    .unwrap();
                let image = assets.resolve_layer(&config, &unit, idx, pose).unwrap();
                assert!(
                    image
                        .frame
                        .rgba()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|p| p[3] != 0),
                    "{name} {theater} {key}"
                );
            }
            count += 1;
        }
        eprintln!("{theater}: decoded {count} civilian buildings on mapped theaters");
        for name in SKIRMISH_UNITS_AND_BUILDINGS {
            let unit = entity(compiled.symbols.template(name).unwrap().0, false);
            let visual = assets
                .resolve_frame(&config, &unit, VisualPose::Idle { elapsed_frames: 0 })
                .unwrap_or_else(|error| panic!("{theater} {name}: {error}"));
            assert!(
                visual
                    .frame
                    .rgba()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] != 0),
                "{theater} {name} body"
            );
            if matches!(
                config.definition(unit.template_id).unwrap().depth_mode,
                ShpDepthMode::Building(_)
            ) {
                let frame = &visual.frame;
                for (i, depth) in frame.depth().iter().enumerate() {
                    if depth.is_finite() {
                        assert!(
                            *depth > (frame.offset_y + (i / frame.width as usize) as i32) as f32,
                            "{theater} {name} buried pixel"
                        );
                    }
                }
            }
            if ["AMCV", "HTNK", "GTNK", "GI", "HTK", "NARADR"].contains(name) {
                let shadow = visual
                    .shadow
                    .unwrap_or_else(|| panic!("{theater} {name} shadow missing"));
                assert!(
                    shadow
                        .rgba()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|pixel| pixel[3] != 0),
                    "{theater} {name} shadow empty"
                );
            }
        }

        for (i, clip) in config.animations.clips.iter().enumerate() {
            for tick in 0..clip.duration() {
                assets
                    .resolve_animation(&config, i, tick)
                    .unwrap_or_else(|e| panic!("{theater} {} tick {tick}: {e}", clip.name));
            }
        }
        for def in config.defs.iter().flatten() {
            let ShpDepthMode::Building(_) = def.depth_mode else {
                continue;
            };
            let name = &def.template_name;
            let mut e = entity(def.template_id, false);
            let host = assets
                .resolve_frame(&config, &e, VisualPose::Idle { elapsed_frames: 0 })
                .unwrap()
                .frame;
            let host_depth = host.depth();
            for (i, l) in config
                .layers(e.template_id)
                .iter()
                .enumerate()
                .filter(|(_, l)| {
                    matches!(l.visual.depth_mode, ShpDepthMode::Mounted(..))
                        || l.state.exit_ability.is_some()
                        || l.name.starts_with("Crane")
                        || l.state.variant.is_some()
                        || matches!(l.name.as_str(), "RepairIcon" | "BuildUp" | "DamagedBody")
                })
            {
                let layout = l.visual.idle;
                let mounted = matches!(l.visual.depth_mode, ShpDepthMode::Mounted(..));
                let facings = if mounted {
                    u32::from(layout.facings)
                } else {
                    1
                };
                for (direction, n) in
                    (0..facings).flat_map(|d| (0..layout.frames).map(move |n| (d, n)))
                {
                    e.facing = ((direction << 16) / facings) as u16;
                    let v = assets
                        .resolve_layer(
                            &config,
                            &e,
                            i,
                            VisualPose::Idle {
                                elapsed_frames: u64::from(n) * u64::from(layout.ticks_per_frame),
                            },
                        )
                        .unwrap_or_else(|err| panic!("{theater} {name} {} {n}: {err}", l.name));
                    if mounted && v.opacity > 0. {
                        let f = &v.frame;
                        assert!(!f.writes_depth());
                        if name == "YAGGUN" && l.name == "Turret" && matches!(direction, 12 | 28) {
                            check_housing_axis(f, theater, direction);
                        }
                        for (j, &z) in f.depth().iter().enumerate() {
                            if !z.is_finite() {
                                continue;
                            }
                            let x = (j % f.width as usize) as i32 + f.offset_x - host.offset_x;
                            let y = (j / f.width as usize) as i32 + f.offset_y - host.offset_y;
                            if (x as u32) < host.width && (y as u32) < host.height {
                                let surface =
                                    host_depth[y as usize * host.width as usize + x as usize];
                                assert!(
                                    z >= surface,
                                    "{theater} {name} {} facing {direction} frame {n} covered at {x},{y}: {z} < {surface}",
                                    l.name
                                );
                            }
                        }
                    }
                    if l.visual.shadow {
                        assert!(v.shadow.is_some(), "{theater} {name} {} {n}", l.name);
                    }
                }
            }
        }
        let radar = entity(compiled.symbols.template("NARADR").unwrap().0, false);
        for (name, start) in [("Activity", 0), ("ActivityDamaged", 46)] {
            let layers = config.layers(compiled.symbols.template("NARADR").unwrap().0);
            let index = layers.iter().position(|l| l.name == name).unwrap();
            let idle = layers[index].visual.idle;
            assert_eq!(
                (idle.start, idle.frames, idle.ticks_per_frame),
                (start, 45, 4)
            );
            for elapsed_frames in [0, 176, 180] {
                let pose = VisualPose::Idle { elapsed_frames };
                let resolved = assets.resolve_layer(&config, &radar, index, pose).unwrap();
                let shadow = resolved.shadow.unwrap();
                assert!(
                    shadow.rgba().as_chunks::<4>().0.iter().any(|p| p[3] != 0),
                    "{theater} {name} {elapsed_frames}"
                );
            }
        }
        for name in ["GrizzlyShell", "RhinoShell"] {
            let mut shell = entity(compiled.symbols.template(name).unwrap().0, false);
            shell.layer = engine_render_proto::Layer::Air;
            let shadow = assets
                .resolve_frame(&config, &shell, VisualPose::Idle { elapsed_frames: 0 })
                .unwrap_or_else(|error| panic!("{theater} {name}: {error}"))
                .shadow
                .unwrap_or_else(|| panic!("{theater} {name} shadow missing"));
            assert!(
                shadow
                    .rgba()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] != 0),
                "{theater} {name} shadow empty"
            );
        }
    }
}

// In profile the crown is the first solid span above the two rotating
// sections. Ignore single-pixel tips and measure against the fixed SHP pivot.
fn check_housing_axis(f: &crate::sprite::SpriteFrame, theater: &str, direction: u32) {
    let (left, right) = f
        .depth()
        .chunks_exact(f.width as usize)
        .find_map(|row| {
            let left = row
                .windows(4)
                .position(|p| p.iter().all(|z| z.is_finite()))?;
            let width = row[left..].iter().take_while(|z| z.is_finite()).count();
            Some((left as i32, (left + width) as i32))
        })
        .expect("missing housing");
    let twice_center = 2 * f.offset_x + left + right;
    assert!(
        twice_center.abs() <= 4,
        "{theater} YAGGUN facing {direction}: crown center {twice_center}/2 px"
    );
}

#[test]
#[ignore = "requires installed retail YR assets in VERA_ASSET_ROOT"]
fn retail_storage_profile_light_tiers() {
    let root = std::env::var_os("VERA_ASSET_ROOT").unwrap();
    let source = crate::app::retail::open_visual_sources(std::path::Path::new(&root)).unwrap();
    let pack = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let rules = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let profile = RuleSources::read(&pack.join("rules/profiles/storage.ini")).unwrap();
    let drivers = RuleSources::read(&pack.join("rules/profiles/drivers.ini")).unwrap();
    let fence = RuleSources::read(&pack.join("rules/profiles/fence.ini")).unwrap();
    let crew = RuleSources::read(&pack.join("rules/profiles/ifv.ini")).unwrap();
    let compiled = compile_layers(
        &rules
            .layers()
            .chain(profile.layers())
            .chain(drivers.layers())
            .chain(fence.layers())
            .chain(crew.layers())
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let bundle = |name: &str| crate::ini::read_bundle(&pack.join(name), 1024 * 1024).unwrap();
    let sidebar = bundle("sidebar.ini")
        + "\n"
        + &bundle("sidebar/profiles/drivers.ini")
        + "\n"
        + &bundle("sidebar/profiles/fence.ini");
    crate::sidebar::SidebarConfig::compile(
        "sidebar.ini",
        &sidebar,
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let audio = bundle("audio.ini") + "\n" + &bundle("audio/profiles/ifv.ini");
    let audio =
        crate::presentation::audio::AudioConfig::compile("audio.ini", &audio, &compiled.symbols)
            .unwrap();
    assert!(!audio.sounds.is_empty());
    #[cfg(feature = "window")]
    {
        let sounds = crate::app::retail::open_audio_sources(std::path::Path::new(&root)).unwrap();
        let player = crate::session::audio_output::AudioPlayer::new(&pack, &sounds, &audio);
        assert_eq!(
            player.decoded_count(),
            audio
                .sounds
                .iter()
                .map(|sound| sound.variants.len())
                .sum::<usize>()
        );
    }
    let text = VisualConfig::read(pack.join("visuals.ini")).unwrap()
        + "\n"
        + &VisualConfig::read(pack.join("visuals/profiles/storage.ini")).unwrap()
        + "\n"
        + &VisualConfig::read(pack.join("visuals/profiles/fence.ini")).unwrap()
        + "\n"
        + &VisualConfig::read(pack.join("visuals/profiles/ifv.ini")).unwrap();
    for theater in ["TEMPERATE", "SNOW", "URBAN", "NEWURBAN", "DESERT", "LUNAR"] {
        let cfg = VisualConfig::compile_for_theater(
            "visuals.ini",
            &text,
            &compiled.rules,
            &compiled.symbols,
            Some(theater),
        )
        .unwrap();
        let mut assets = VisualAssets::load(&cfg, &source, AssetLimits::default()).unwrap();
        for (name, count) in [("GAREFN", 3), ("NAREFN", 8), ("YAREFN", 0)] {
            let e = entity(compiled.symbols.template(name).unwrap().0, false);
            let mut total = 0;
            for (index, layer) in cfg.layers(e.template_id).iter().enumerate() {
                if !layer.name.starts_with("Lights") {
                    continue;
                }
                total += 1;
                for elapsed_frames in [0, 4, 8] {
                    let v = assets
                        .resolve_layer(&cfg, &e, index, VisualPose::Idle { elapsed_frames })
                        .unwrap();
                    assert!(
                        v.frame.rgba().as_chunks::<4>().0.iter().any(|p| p[3] != 0),
                        "{theater} {name} {} {elapsed_frames}",
                        layer.name
                    );
                }
            }
            assert_eq!(total, count, "{theater} {name}");
        }
    }
}
