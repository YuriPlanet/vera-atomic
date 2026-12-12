// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    Source, entity, rules, shp,
    voxel::{voxel_bytes, voxel_hva},
};
use crate::visuals::{AssetLimits, VisualAssets, VisualConfig, VisualPose};
use engine_schema::{Compilation, RuleSources, compile_ini, compile_layers};
use std::{collections::BTreeMap, sync::Arc};

fn skirmish_pack() -> Compilation {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack/rules.ini");
    let sources = RuleSources::read(&path).unwrap();
    compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap()
}

const PROFILE: &str = "[VisualAssets]\nSelectedProfile=Cold\n[AssetProfile:Cold]\nExtension=sno\nSecond=A\nFallbackSecond=G\n";
const SKIRMISH_UNITS_AND_BUILDINGS: &[&str] = &[
    "ORCA",
    "BEAG",
    "MaverickRound",
    "Maverick2Round",
    "AMCV",
    "SMCV",
    "CMIN",
    "HARV",
    "GI",
    "GI_Deployed",
    "E2",
    "ENGINEER",
    "GTNK",
    "HTNK",
    "FV",
    "HTK",
    "GACNST",
    "NACNST",
    "GAPOWR",
    "NAPOWR",
    "GAREFN",
    "NAREFN",
    "GAPILE",
    "NAHAND",
    "GAWEAP",
    "NAWEAP",
    "GAAIRC",
    "NARADR",
    "GAPILL",
    "NALASR",
    "GAWALL",
    "NAWALL",
    "CAOILD",
];

#[test]
fn automatic_profiles_choose_theater_and_expand_unit_palette() {
    let compiled = rules();
    let mut text =
        String::from("[VisualAssets]\nSelectedProfile=Auto\nFallbackProfile=TEMPERATE\n");
    for (name, ext) in [
        ("TEMPERATE", "tem"),
        ("SNOW", "sno"),
        ("URBAN", "urb"),
        ("NEWURBAN", "ubn"),
        ("DESERT", "des"),
        ("LUNAR", "lun"),
    ] {
        text.push_str(&format!("[AssetProfile:{name}]\nExtension={ext}\n"));
    }
    text.push_str("[Visual:Tank]\nKind=SHP\nImage=gtank.shp\nPalette=unit{ext}.pal\nImageDiscovery=Extension\n");
    for (name, ext) in [
        ("temperate", "tem"),
        ("SnOw", "sno"),
        ("urban", "urb"),
        ("newurban", "ubn"),
        ("desert", "des"),
        ("lunar", "lun"),
        ("unknown", "tem"),
    ] {
        let config = VisualConfig::compile_for_theater(
            "v",
            &text,
            &compiled.rules,
            &compiled.symbols,
            Some(name),
        )
        .unwrap();
        let source = Source(BTreeMap::from([
            (format!("gtank.{ext}"), shp()),
            (format!("unit{ext}.pal"), vec![10; 768]),
        ]));
        assert!(
            VisualAssets::load(&config, &source, AssetLimits::default()).is_ok(),
            "{name}"
        );
    }
    let missing = text.replace("FallbackProfile=TEMPERATE\n", "");
    assert!(
        VisualConfig::compile_for_theater(
            "v",
            &missing,
            &compiled.rules,
            &compiled.symbols,
            Some("unknown")
        )
        .is_err()
    );
}

#[test]
fn skirmish_pack_visuals_compile_for_all_theaters() {
    let compiled = skirmish_pack();
    let text = &VisualConfig::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/scenarios/skirmish-pack/visuals.ini"
    ))
    .unwrap();
    for theater in ["TEMPERATE", "SNOW", "URBAN", "NEWURBAN", "DESERT", "LUNAR"] {
        let config = VisualConfig::compile_for_theater(
            "visuals.ini",
            text,
            &compiled.rules,
            &compiled.symbols,
            Some(theater),
        )
        .unwrap();
        let palette = match theater {
            "TEMPERATE" => "temperat.pal",
            "NEWURBAN" => "urbann.pal",
            "SNOW" => "snow.pal",
            "URBAN" => "urban.pal",
            "DESERT" => "desert.pal",
            _ => "lunar.pal",
        };
        for def in ["OreField", "GemField"] {
            let id = compiled
                .symbols
                .iter()
                .find(|s| s.kind == engine_schema::RuleKind::TileResource && s.name == def)
                .unwrap()
                .id;
            let visual = config.resource_definition(id).unwrap();
            assert_eq!(visual.palette, palette);
            assert!(!visual.writes_depth);
        }
        assert_eq!(config.cursors.clips.len(), 26);
        assert_eq!(
            config.ability_cursor(compiled.symbols.ability("CaptureBuilding").unwrap()),
            Some(crate::visuals::CursorState::Capture)
        );
        assert_eq!(config.insignia.badges.len(), 2);
        assert_eq!(config.insignia.pips.len(), 4);
        assert!(config.rally.is_some());
        for name in SKIRMISH_UNITS_AND_BUILDINGS {
            let template = compiled.symbols.template(name).unwrap();
            assert!(config.definition(template.0).is_some(), "{theater} {name}");
        }
        assert!(config.has_state_tints(), "{theater}");
        for name in [
            "HTNK", "NACNST", "GAWEAP", "NAWEAP", "GTNK", "FV", "HTK", "GAPOWR", "NARADR",
        ] {
            assert_eq!(
                config
                    .emitters(compiled.symbols.template(name).unwrap().0)
                    .len(),
                1,
                "{theater} {name}"
            );
        }
        for name in ["GI", "E2", "TESLA"] {
            assert!(
                config
                    .emitters(compiled.symbols.template(name).unwrap().0)
                    .is_empty(),
                "{theater} {name}"
            );
        }
        for name in [
            "GrizzlyShell",
            "RhinoShell",
            "FlakGroundShell",
            "FlakAirShell",
            "IFVMissile",
        ] {
            let template = compiled.symbols.template(name).unwrap();
            let visual = config.definition(template.0).unwrap();
            assert_eq!(visual.impact_shake, 0, "{theater} {name}");
            assert!(visual.light.is_none(), "{theater} {name}");
            assert!(visual.flash.is_none(), "{theater} {name}");
            assert_eq!(
                visual.trail.is_some(),
                name == "IFVMissile",
                "{theater} {name}"
            );
            if let Some(trail) = visual.trail {
                assert_eq!(trail.color, [216, 216, 255]);
                assert_eq!(trail.width, 1);
            }
        }
    }
}

#[test]
fn spawn_colors_follow_dense_house_order() {
    let compiled = skirmish_pack();
    let text = &VisualConfig::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/scenarios/skirmish-pack/visuals.ini"
    ))
    .unwrap();
    let mut config = VisualConfig::compile_for_theater(
        "visuals.ini",
        text,
        &compiled.rules,
        &compiled.symbols,
        Some("TEMPERATE"),
    )
    .unwrap();
    // CnCNet chooser order: yellow, red, blue, green, orange, cyan, purple, pink.
    let colors: Vec<_> = (0..8)
        .map(|id| config.house_colors(id).unwrap()[7])
        .collect();
    let [yellow, red, blue, green, orange, cyan, purple, pink] = colors.as_slice() else {
        panic!("expected eight launcher colors");
    };
    assert!(yellow.r > yellow.b && yellow.g > yellow.b * 2);
    assert!(red.r > red.g * 2 && red.r > red.b * 2);
    assert!(blue.b > blue.r * 2 && blue.b > blue.g);
    assert!(green.g > green.r && green.g > green.b * 2);
    assert!(orange.r > orange.g && orange.g > orange.b);
    assert!(cyan.b > cyan.r * 2 && cyan.g > cyan.r * 2);
    assert!(purple.b > purple.r && purple.r > purple.g);
    assert_eq!([pink.r, pink.g, pink.b], [154, 96, 142]);
    assert_eq!([red.r, red.g, red.b], [154, 24, 24]);
    let local = *config.house_colors(1).unwrap();
    let ai = *config.house_colors(5).unwrap();
    config.apply_house_color_indices(&[1, 5]);
    assert_eq!(*config.house_colors(0).unwrap(), local);
    assert_eq!(*config.house_colors(1).unwrap(), ai);
}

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
        for (art, index) in config.overlay_frames() {
            assert!(
                assets.overlay_frame(art, index).is_some(),
                "{theater} missing {art:?} frame {index}"
            );
        }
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
            if matches!(*name, "NAWEAP" | "GAWEAP" | "NAREFN" | "CAOILD") {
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

#[test]
fn candidates_choose_profile_then_generic_then_literal_and_share_materials() {
    let compiled = rules();
    let ini = format!(
        "{PROFILE}[Visual:Tank]\nKind=SHP\nImage=gtank.shp\nPalette=unit.pal\nImageDiscovery=Letters\n[Visual:Plan]\nKind=SHP\nImage=gGank.shp\nPalette=unit.pal\n"
    );
    let config = VisualConfig::compile("v", &ini, &compiled.rules, &compiled.symbols).unwrap();
    let tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let plan = entity(compiled.symbols.template("Plan").unwrap().0, false);
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let source = Source(BTreeMap::from([
        ("ggank.shp".into(), shp()),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let a = assets.resolve_frame(&config, &tank, pose).unwrap();
    let b = assets.resolve_frame(&config, &plan, pose).unwrap();
    assert!(Arc::ptr_eq(&a.frame, &b.frame));

    let source = Source(BTreeMap::from([
        ("gtank.shp".into(), shp()),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    let single = ini.split("[Visual:Plan]").next().unwrap();
    let config = VisualConfig::compile("v", single, &compiled.rules, &compiled.symbols).unwrap();
    assert!(VisualAssets::load(&config, &source, AssetLimits::default()).is_ok());
    let literal = single.replace("ImageDiscovery=Letters\n", "");
    let source = Source(BTreeMap::from([
        ("gaank.shp".into(), shp()),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    let config = VisualConfig::compile("v", &literal, &compiled.rules, &compiled.symbols).unwrap();
    assert!(VisualAssets::load(&config, &source, AssetLimits::default()).is_err());
}

#[test]
fn extension_and_letter_discovery_validate_selection_and_first_present_asset() {
    let compiled = rules();
    let visual =
        "[Visual:Tank]\nKind=SHP\nImage=gtank.shp\nPalette=unit.pal\nImageDiscovery=Both\n";
    let text = format!("{PROFILE}{visual}");
    let config = VisualConfig::compile("v", &text, &compiled.rules, &compiled.symbols).unwrap();
    let source = Source(BTreeMap::from([
        ("gaank.sno".into(), shp()),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    assert!(VisualAssets::load(&config, &source, AssetLimits::default()).is_ok());
    let source = Source(BTreeMap::from([
        ("gaank.sno".into(), vec![0]),
        ("ggank.sno".into(), shp()),
        ("gtank.shp".into(), shp()),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    let error = match VisualAssets::load(&config, &source, AssetLimits::default()) {
        Ok(_) => panic!("corrupt first candidate must not silently fall back"),
        Err(error) => error,
    };
    assert_eq!(error.source, "gtank.shp");
    assert!(error.message.to_ascii_lowercase().contains("gaank.sno"));
    for invalid in [
        visual.to_owned(),
        text.replace("SelectedProfile=Cold", "SelectedProfile=Missing"),
        text.replace("Second=A", "Second=AA"),
        text.replace("Extension=sno", "Extension=../sno"),
        text.replace("Extension=sno\n", ""),
        text.replace("ImageDiscovery=Both", "ImageDiscovery=unknown"),
    ] {
        assert!(VisualConfig::compile("v", &invalid, &compiled.rules, &compiled.symbols).is_err());
    }
    let letters_only = text
        .replace("Extension=sno\n", "")
        .replace("ImageDiscovery=Both", "ImageDiscovery=Letters");
    assert!(VisualConfig::compile("v", &letters_only, &compiled.rules, &compiled.symbols).is_ok());
}

#[test]
fn raw_directory_fallback_preserves_path_components() {
    use engine_assets::DirectorySource;
    use std::time::{SystemTime, UNIX_EPOCH};
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory =
        std::env::temp_dir().join(format!("vera-discovery-{}-{suffix}", std::process::id()));
    struct Temp(std::path::PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(self.0.join("images/gtank.shp"));
            let _ = std::fs::remove_file(self.0.join("images/gaank.sno"));
            let _ = std::fs::remove_file(self.0.join("unit.pal"));
            let _ = std::fs::remove_dir(self.0.join("images"));
            let _ = std::fs::remove_dir(&self.0);
        }
    }
    std::fs::create_dir(&directory).unwrap();
    let temporary = Temp(directory);
    std::fs::create_dir(temporary.0.join("images")).unwrap();
    std::fs::write(temporary.0.join("images/gtank.shp"), shp()).unwrap();
    std::fs::write(temporary.0.join("unit.pal"), vec![0; 768]).unwrap();
    let source = DirectorySource::open(&temporary.0).unwrap();
    let compiled = rules();
    let text = format!(
        "{PROFILE}[Visual:Tank]\nKind=SHP\nImage=images/gtank.shp\nPalette=unit.pal\nImageDiscovery=Both\n"
    );
    let config = VisualConfig::compile("v", &text, &compiled.rules, &compiled.symbols).unwrap();
    assert!(VisualAssets::load(&config, &source, AssetLimits::default()).is_ok());
    std::fs::write(temporary.0.join("images/gaank.sno"), vec![0]).unwrap();
    let refreshed = DirectorySource::open(&temporary.0).unwrap();
    assert!(
        VisualAssets::load(&config, &refreshed, AssetLimits::default()).is_err(),
        "nested replacement is tried before the valid literal"
    );
}

#[test]
fn discovered_parts_are_optional_but_present_parts_require_hva() {
    let compiled = compile_ini("rules.ini", "[Entity:Tank]\n[Tag:Alternate]\n").unwrap();
    let ini = "[Visual:Tank]\nKind=VXL\nImage=tank.vxl\nPalette=unit.pal\nVoxelParts=yes\nAlternate.Tag=Alternate\nIdle.Frames=2\nShadow=yes\nShadowIndex=1\n";
    let config = VisualConfig::compile("v", ini, &compiled.rules, &compiled.symbols).unwrap();
    let no_discovery = ini
        .replace("VoxelParts=yes\n", "")
        .replace("Alternate.Tag=Alternate\n", "");
    assert!(
        VisualConfig::compile("v", &no_discovery, &compiled.rules, &compiled.symbols).is_err(),
        "literal VXL still requires HVA"
    );
    let explicit = format!(
        "{ini}[Layer:Tank:AuthoredTurret]\nKind=VXL\nImage=tanktur.vxl\nHVA=tanktur.hva\nPalette=unit.pal\nFacing=Turret\n"
    );
    let explicit =
        VisualConfig::compile("v", &explicit, &compiled.rules, &compiled.symbols).unwrap();
    let template = compiled.symbols.template("Tank").unwrap().0;
    assert_eq!(
        explicit.layers(template).len(),
        2,
        "explicit turret suppresses the generated duplicate"
    );
    let base = voxel_bytes();
    let mut body = base[..32].to_vec();
    body[20..24].copy_from_slice(&2_u32.to_le_bytes());
    body[24..28].copy_from_slice(&2_u32.to_le_bytes());
    body.extend_from_slice(&base[32..60]);
    let mut extra = base[32..60].to_vec();
    extra[..16].fill(0);
    extra[..5].copy_from_slice(b"extra");
    body.extend_from_slice(&extra);
    body.extend_from_slice(&base[60..88]);
    body.extend_from_slice(&base[88..180]);
    body.extend_from_slice(&base[88..180]);
    let one_hva = voxel_hva();
    let mut animated_hva = one_hva[..24].to_vec();
    animated_hva[16..20].copy_from_slice(&2_u32.to_le_bytes());
    animated_hva[20..24].copy_from_slice(&2_u32.to_le_bytes());
    animated_hva.extend_from_slice(&one_hva[24..40]);
    let mut extra_name = [0; 16];
    extra_name[..5].copy_from_slice(b"extra");
    animated_hva.extend_from_slice(&extra_name);
    for _ in 0..4 {
        animated_hva.extend_from_slice(&one_hva[40..88]);
    }
    let source = |include_hva: bool| {
        let mut map = BTreeMap::from([
            ("tank.vxl".into(), body.clone()),
            ("tank.hva".into(), animated_hva.clone()),
            ("tanktur.vxl".into(), voxel_bytes()),
            ("tankwo.vxl".into(), body.clone()),
            ("tankwo.hva".into(), animated_hva.clone()),
            ("unit.pal".into(), vec![10; 768]),
        ]);
        if include_hva {
            map.insert("tanktur.hva".into(), voxel_hva());
        }
        Source(map)
    };
    assert!(VisualAssets::load(&config, &source(false), AssetLimits::default()).is_err());
    let mut missing_main = source(true);
    missing_main.0.remove("tank.vxl");
    assert!(VisualAssets::load(&config, &missing_main, AssetLimits::default()).is_err());
    let mut missing_alt = source(true);
    missing_alt.0.remove("tankwo.vxl");
    missing_alt.0.remove("tankwo.hva");
    let mut without_alternate =
        VisualAssets::load(&config, &missing_alt, AssetLimits::default()).unwrap();
    let tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let idle = VisualPose::Idle { elapsed_frames: 0 };
    let plain = without_alternate
        .resolve_frame_variant_on_ramp(&config, &tank, idle, None, false)
        .unwrap();
    let fallback = without_alternate
        .resolve_frame_variant_on_ramp(&config, &tank, idle, None, true)
        .unwrap();
    assert!(Arc::ptr_eq(&plain.frame, &fallback.frame));
    let mut assets = VisualAssets::load(&config, &source(true), AssetLimits::default()).unwrap();
    assert!(assets.has_layer(tank.template_id, 0));
    assert!(!assets.has_layer(tank.template_id, 1));
    let pose = VisualPose::Moving { elapsed_frames: 3 };
    assert!(assets.resolve_layer(&config, &tank, 0, pose).is_ok());
    let normal = assets
        .resolve_frame_variant_on_ramp(&config, &tank, pose, None, false)
        .unwrap();
    let alternate = assets
        .resolve_frame_variant_on_ramp(&config, &tank, pose, None, true)
        .unwrap();
    assert!(!Arc::ptr_eq(&normal.frame, &alternate.frame));
    let normal_again = assets
        .resolve_frame_variant_on_ramp(&config, &tank, pose, None, false)
        .unwrap();
    assert!(Arc::ptr_eq(&normal.frame, &normal_again.frame));
}

#[test]
fn generated_parts_count_toward_the_layer_limit() {
    let compiled = rules();
    let base =
        "[Visual:Tank]\nKind=VXL\nImage=tank.vxl\nHVA=tank.hva\nPalette=unit.pal\nVoxelParts=yes\n";
    for (count, valid) in [(62, true), (63, false), (64, false)] {
        let mut text = base.to_owned();
        for index in 0..count {
            text.push_str(&format!(
                "[Layer:Tank:L{index:02}]\nKind=SHP\nImage=l{index}.shp\nPalette=unit.pal\n"
            ));
        }
        assert_eq!(
            VisualConfig::compile("v", &text, &compiled.rules, &compiled.symbols).is_ok(),
            valid,
            "{count} explicit layers"
        );
    }
}

#[test]
fn skirmish_infantry_walk_uses_all_eight_authored_directions() {
    let compiled = skirmish_pack();
    let text = &VisualConfig::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/scenarios/skirmish-pack/visuals.ini"
    ))
    .unwrap();
    let config = VisualConfig::compile("v", text, &compiled.rules, &compiled.symbols).unwrap();
    for name in ["GI", "E2", "ENGINEER"] {
        let def = config
            .definition(compiled.symbols.template(name).unwrap().0)
            .unwrap();
        let seq = def.infantry.as_ref().unwrap();
        let walk = seq.layout(3).unwrap();
        for (heading, group) in [5, 4, 3, 2, 1, 0, 7, 6].into_iter().enumerate() {
            for tick in 0..=18 {
                assert_eq!(
                    seq.frame(walk, heading as u16 * 8192, tick),
                    Some(8 + 6 * group + (tick / 3 % 6) as u32),
                    "{name} {heading} {tick}"
                );
            }
        }
    }
}

#[test]
fn yr_visual_library_is_independent_of_unit_names_and_rule_encoding() {
    let compiled = compile_ini(
        "sample",
        "[Entity:Flight]\n[Entity:Worker]\n[Entity:Guard]\n",
    )
    .unwrap();
    let original = compiled.rules.fingerprint();
    let library = include_str!("../../../scenarios/skirmish-pack/yr-core/visuals.ini");
    let host = r#"
[Visual:Flight]
@Preset=YRAircraft
Image=beag.vxl
HVA=beag.hva
[Visual:Worker]
@Preset=YRInfantry
Image=engineer.shp
Sequence=YREngineer
[Visual:Guard]
@Preset=YRInfantry
Image=gi.shp
Sequence=YRDeployed
[Layer:Guard:Setup]
@Preset=YRDeploy
Image=gi.shp
When.Replaces=Worker
[Layer:Worker:Pack]
@Preset=YRUndeploy
Image=gi.shp
When.Replaces=Guard
"#;
    let config = VisualConfig::compile(
        "sample",
        &format!("{PROFILE}{library}\n{host}"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let id = |n: &str| compiled.symbols.template(n).unwrap().0;
    let flight = config.definition(id("Flight")).unwrap();
    assert_eq!(flight.idle.facings, 32);
    assert!(flight.shadow);
    let seq = |n: &str| config.definition(id(n)).unwrap().infantry.as_ref().unwrap();
    assert_eq!(
        [5, 7, 8].map(|a| seq("Worker").layout(a).unwrap().start),
        [212, 228, 164]
    );
    assert_eq!(seq("Guard").layout(29).unwrap().start, 315);
    assert_eq!(config.layers(id("Guard"))[0].visual.idle.duration(), 15);
    let reverse = config.layers(id("Worker"))[0]
        .visual
        .infantry
        .as_ref()
        .unwrap();
    let ready = reverse.layout(0).unwrap();
    assert_eq!(reverse.frame(ready, 0, 1), Some(287));
    assert_eq!(reverse.frame(ready, 32768, 1), Some(279));
    assert_eq!(compiled.rules.fingerprint(), original);
}
