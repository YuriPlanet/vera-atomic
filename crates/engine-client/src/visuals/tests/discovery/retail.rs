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
    let mut reference = None;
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
        check_building_strips(&config, &mut assets, &compiled.symbols, theater);
        let geometry = silo_geometry(&config, &mut assets, &compiled.symbols, theater);
        if let Some(previous) = &reference {
            assert!(
                &geometry == previous,
                "{theater} changed the composite silo shape"
            );
        } else {
            reference = Some(geometry);
        }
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
                (start, 46, 4)
            );
            for (elapsed_frames, index_in_strip) in [(0, 0), (180, 45), (183, 45), (184, 0)] {
                let pose = VisualPose::Idle { elapsed_frames };
                let resolved = assets.resolve_layer(&config, &radar, index, pose).unwrap();
                assert_eq!(
                    resolved.frame_index,
                    start + index_in_strip,
                    "{theater} {name}"
                );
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

// Several ART slots share one SHP. Check the actual resolved boundary on both
// sides of the damage threshold, including the rest pose after construction.
// The generic body is transparent in the main theaters. Snow supplies a separate
// tower in that image and leaves exactly its pixels out of some operating poses.
fn silo_geometry(
    cfg: &VisualConfig,
    assets: &mut VisualAssets,
    symbols: &engine_schema::Symbols,
    theater: &str,
) -> Vec<Vec<(i32, i32)>> {
    let e = entity(symbols.template("NAMISL").unwrap().0, false);
    let layers = cfg.layers(e.template_id);
    let mut pixels = |name: &str, frame: u32| {
        let f = if name == "Body" {
            assets
                .resolve_frame(cfg, &e, VisualPose::Idle { elapsed_frames: 0 })
                .unwrap()
                .frame
        } else {
            let index = layers.iter().position(|l| l.name == name).unwrap();
            let ticks = layers[index].visual.idle.ticks_per_frame;
            assets
                .resolve_layer(
                    cfg,
                    &e,
                    index,
                    VisualPose::Idle {
                        elapsed_frames: u64::from(frame * ticks),
                    },
                )
                .unwrap()
                .frame
        };
        assert!(f.writes_depth());
        let width = f.width as usize;
        f.rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, p)| p[3] != 0)
            .map(|(i, _)| {
                (
                    f.offset_x + (i % width) as i32,
                    f.offset_y + (i / width) as i32,
                )
            })
            .collect::<Vec<_>>()
    };
    let mut geometry = Vec::new();
    for suffix in ["", "Damaged"] {
        let tower = pixels(&format!("Layer_Backplate{suffix}"), 0);
        assert_eq!(
            tower.len(),
            if theater == "SNOW" { 2358 } else { 0 },
            "{theater} tower {suffix}"
        );
        let (body, count) = if suffix.is_empty() {
            ("Body", 10552)
        } else {
            ("Layer_DamagedBody", 10755)
        };
        let mut closed = pixels(body, 0);
        assert_eq!(closed.len(), count, "{theater} {body}");
        closed.sort_unstable();
        assert!(tower.iter().all(|p| closed.binary_search(p).is_ok()));
        geometry.push(closed);
        for (part, count) in [("Open", 16), ("Ready", 1), ("Close", 16)] {
            let name = format!("Layer_{part}{suffix}");
            let index = layers.iter().position(|l| l.name == name).unwrap();
            assert!(layers[index].state.replace_body);
            assert_eq!(layers[index].visual.idle.frames, count);
            for i in 0..count {
                let mut shape = pixels(&name, i);
                let ink = shape.len();
                shape.extend(&tower);
                shape.sort_unstable();
                shape.dedup();
                if part == "Open" && i == 0 {
                    assert_eq!(geometry.last(), Some(&shape), "{theater} {name} first pose");
                }
                if part == "Ready" {
                    assert_eq!(
                        shape.len(),
                        ink + tower.len(),
                        "{theater} {name} tower must be unobstructed"
                    );
                }
                geometry.push(shape);
            }
        }
    }
    geometry
}

fn check_building_strips(
    cfg: &VisualConfig,
    assets: &mut VisualAssets,
    symbols: &engine_schema::Symbols,
    theater: &str,
) {
    for (name, slot, frames) in [
        ("GAOREP", "Activity", 8),
        ("GASPYSAT", "Activity", 16),
        ("NAINDP", "Activity", 13),
        ("YAPPET", "Activity", 5),
        ("CAHOSP", "Activity", 2),
        ("CATHOSP", "Activity", 2),
        ("CAMOV02", "Activity", 2),
        ("CASEAT02", "Activity", 20),
        ("YACNST", "Productionanim", 18),
        ("GAYARD", "Delivery", 42),
        ("NAYARD", "Delivery", 41),
        ("YAYARD", "Delivery", 16),
        ("YAYARD", "Idle", 16),
        ("YAYARD", "ActiveThree", 16),
    ] {
        let e = entity(symbols.template(name).unwrap().0, false);
        let layers = cfg.layers(e.template_id);
        for (suffix, start) in [("", 0), ("Damaged", frames)] {
            let mut resolve = |slot: &str, count: u32| {
                let key = format!("Layer_{slot}{suffix}");
                let i = layers.iter().position(|l| l.name == key).unwrap();
                let layout = layers[i].visual.idle;
                assert_eq!(layout.frames, count, "{theater} {name} {key}");
                let elapsed_frames = layout.duration() - 1;
                let v = assets
                    .resolve_layer(cfg, &e, i, VisualPose::Idle { elapsed_frames })
                    .unwrap();
                assert_eq!(v.frame_index, start + frames - 1, "{theater} {name} {key}");
                v
            };
            let last = resolve(slot, frames);
            if name == "YACNST" {
                let rest = resolve("Idleanim", 1);
                assert!(
                    last.frame.rgba() == rest.frame.rgba(),
                    "{theater} {name} {suffix}"
                );
                assert!(last.shadow.is_some() && last.shadow == rest.shadow);
            }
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
                    if matches!(layer.name.as_str(), "Layer_Lights" | "Layer_LightsDamaged") {
                        let tier = format!("{}3", layer.name);
                        let i = cfg
                            .layers(e.template_id)
                            .iter()
                            .position(|l| l.name == tier)
                            .unwrap();
                        let other = assets
                            .resolve_layer(&cfg, &e, i, VisualPose::Idle { elapsed_frames })
                            .unwrap();
                        assert!(layer.visual.image.ends_with("refnl3.shp"));
                        assert!(
                            v.frame == other.frame && v.shadow == other.shadow,
                            "{theater} {name} {tier}"
                        );
                    }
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
