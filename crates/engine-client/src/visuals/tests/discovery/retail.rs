// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::visuals::config::ShpDepthMode;

#[test]
#[ignore = "requires installed retail YR assets in VERA_ASSET_ROOT"]
fn retail_skirmish_pack_loads_retail_visuals_when_assets_available() {
    let root = std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT");
    let compiled = skirmish_pack();
    let pack = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let text = &VisualConfig::read(pack.join("visuals.ini")).unwrap();
    let mut source = crate::app::retail::open_visual_sources(std::path::Path::new(&root)).unwrap();
    source.mount_pack(&pack).unwrap();
    // An unmodified retail installation has no expansion digits. Test presence
    // independently of the decoder, so a broken or partial sheet still fails.
    let digits_present = engine_assets::ArchiveSource::read(
        &source,
        "digits.shp",
        AssetLimits::default().max_asset_bytes,
    )
    .unwrap()
    .is_some();
    assert!(
        digits_present
            || source
                .mount_warnings()
                .iter()
                .any(|w| w.contains("[Mix:Archive_ExpansionArt]"))
    );
    eprintln!("Expansion health digits present={digits_present}");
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
        let digits = &config.insignia.digits.as_ref().unwrap().art;
        assert_eq!(digits.image, "digits.shp");
        let mut glyphs = 0;
        for (art, index) in config.overlay_frames() {
            glyphs += usize::from(art == digits);
            assert_eq!(
                assets.overlay_frame(art, index).is_some(),
                art != digits || digits_present,
                "{theater} {art:?} frame {index}"
            );
        }
        assert_eq!(glyphs, 3 * 11, "three sets of digits and separators");
        let registry = include_str!("../../../../../../docs/reference/garrison-buildings.csv");
        let mapped = registry.lines().skip(1).filter_map(|line| {
            let mut fields = line.split(',');
            let name = fields.next().unwrap();
            let sources = fields.nth(3).unwrap();
            sources
                .split('|')
                .any(|value| value == theater)
                .then_some(name)
        });
        // The official map census and the extra research sites are separate inputs.
        let additions = ["CAWA2A", "CAWA2B", "CARUS03", "CAWASH16"];
        let mut count = 0;
        for name in mapped.chain(additions) {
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
            for key in ["Layer_DamagedBody", "Layer_Occupied"] {
                if name == "CAWASH16" && key == "Layer_Occupied" {
                    assert!(!config.layers(id.0).iter().any(|l| l.name == key));
                    continue;
                }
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
        eprintln!(
            "{theater}: decoded {} mapped civilian buildings and {} additional sites",
            count - additions.len(),
            additions.len()
        );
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
            if ["AMCV", "HTNK", "MTNK", "E1", "HTK", "NARADR"].contains(name) {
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
                        || l.name.starts_with("Layer_Crane")
                        || l.state.variant.is_some()
                        || matches!(
                            l.name.as_str(),
                            "Layer_RepairIcon" | "Layer_BuildUp" | "Layer_DamagedBody"
                        )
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
                        audit_building_slot(name, &l.name, l.visual.depth_bias, f, &host);
                        if name == "YAGGUN"
                            && l.name == "Layer_Turret"
                            && matches!(direction, 12 | 28)
                        {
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
        for (name, start) in [("Layer_Activity", 0), ("Layer_ActivityDamaged", 46)] {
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
        for name in ["105mm_Projectile", "120mm_Projectile"] {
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

// Values derived from the host animation slot, including damaged frames.
fn audit_building_slot(
    name: &str,
    layer: &str,
    bias: i32,
    f: &Arc<crate::sprite::SpriteFrame>,
    host: &Arc<crate::sprite::SpriteFrame>,
) {
    let layer = layer.strip_suffix("Damaged").unwrap_or(layer);
    let (z, sort) = match (name, layer) {
        ("CAAIRP", "Layer_Activity") => (-3, -15),
        ("CAAIRP", "Layer_Flag") => (102, 6),
        ("CASLAB", "Layer_Flag") => (52, 6),
        ("YAPSYT", "Layer_Active" | "Layer_DamagedActive") => (52, -15),
        ("NAIRON", "Layer_Ready" | "Layer_Standby") => (9, -15),
        ("GACSPH", "Layer_Ready" | "Layer_Standby") => (22, 27),
        ("YAGNTC", "Layer_Standby") => (202, -15),
        ("YAGNTC", "Layer_Ready") => (52, -15),
        ("YAPPET" | "GAWEAT", "Layer_Ready" | "Layer_Standby") => (22, 17),
        ("NAMISL", "Layer_Ready") => (6, 17),
        _ => return,
    };
    assert_eq!((bias, f.sort_adjust()), (z, sort as f32), "{name} {layer}");
    if let Some(index) = f
        .depth()
        .iter()
        .enumerate()
        .position(|(i, d)| d.is_finite() && f.rgba()[4 * i + 3] != 0)
    {
        verify_overlap(host, f, index, sort);
    }
    let bottom = (f.offset_y + f.height as i32 - 1) as f32;
    for (index, &depth) in f.depth().iter().enumerate().filter(|(_, d)| d.is_finite()) {
        let row = f.offset_y + (index / f.width as usize) as i32;
        let local = crate::sprite::depth::mounted(row as f32, bottom);
        assert!(depth >= local + z as f32);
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
                if !layer.name.starts_with("Layer_Lights") {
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

// Retain the real depth-writing host. Move a one-pixel witness across the
// layer's static depth threshold and then its independent painter order.
fn verify_overlap(
    host: &Arc<crate::sprite::SpriteFrame>,
    frame: &Arc<crate::sprite::SpriteFrame>,
    index: usize,
    sort: i32,
) {
    use crate::{
        Camera,
        sprite::{self, SpriteFrame, SpriteInstance, SpriteScene},
        terrain::TerrainIndex,
    };
    use engine_render_proto::{Handle, TerrainPacket};
    let x = frame.offset_x + (index % frame.width as usize) as i32;
    let y = frame.offset_y + (index / frame.width as usize) as i32;
    let camera = Camera {
        center: [0.; 2],
        zoom: 1.,
        size: [1024.; 2],
    };
    let terrain = TerrainIndex::new(&TerrainPacket::default());
    let point = [512.5 + x as f32, 512.5 + y as f32];
    let instance = |id, frame, primary| SpriteInstance {
        entity: Handle(id),
        frame,
        primary,
        position: [0.; 3],
        opacity: 1.,
        tint: [1.; 3],
        lighting: [1.; 4],
        pickable: true,
        pick_through: false,
        band: Default::default(),
        depth_offset: 0.,
        color_mask: [0; 3],
        ignore_fog: false,
    };
    let z = frame.depth()[index];
    for (opaque, depth, order, winner) in [
        (true, z - 1., sort + 1, 1),
        (true, z + 1., sort - 1, 2),
        (false, z + 1., sort - 1, 1),
        (false, z + 1., sort + 1, 2),
    ] {
        let other = SpriteFrame::new(1, 1, x, y, vec![255; 4], vec![depth])
            .with_world_depth(false, opaque)
            .with_sort_adjust(order);
        let scene = SpriteScene {
            instances: vec![
                instance(1, host.clone(), true),
                instance(1, frame.clone(), false),
                instance(2, Arc::new(other), true),
            ],
        };
        assert_eq!(
            sprite::pick(&camera, &terrain, &scene, point),
            Some(Handle(winner)),
            "opaque={opaque}, depth={depth}, order={order}, z={z}, sort={sort}"
        );
    }
}
