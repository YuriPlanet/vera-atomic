// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    Source, entity, rules, shp,
    voxel::{voxel_bytes, voxel_hva},
};
use crate::app::skirmish::pack::compiled_pack as skirmish_pack;
use crate::visuals::{AssetLimits, VisualAssets, VisualConfig, VisualPose};
use engine_schema::{RuleSources, compile_ini, compile_layers};
use std::{collections::BTreeMap, sync::Arc};

const PROFILE: &str = "[VisualAssets]\nSelectedProfile=Cold\n[AssetProfile:Cold]\nExtension=sno\nSecond=A\nFallbackSecond=G\n";
mod cursors;
mod mounts;
mod roster;
use roster::SKIRMISH_UNITS_AND_BUILDINGS;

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
fn skirmish_pack_naval_wake_and_sinking_follow_stock_weights() {
    let compiled = skirmish_pack();
    let text = &VisualConfig::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/scenarios/skirmish-pack/visuals.ini"
    ))
    .unwrap();
    let config =
        VisualConfig::compile("visuals.ini", text, &compiled.rules, &compiled.symbols).unwrap();
    for (name, sink_frames, interval) in [
        ("DEST", 18, 8),
        ("HYD", 0, 8),
        ("LCRF", 0, 10),
        ("SAPC", 0, 10),
    ] {
        let def = config
            .definition(compiled.symbols.template(name).unwrap().0)
            .unwrap();
        assert_eq!(def.sink_frames, sink_frames, "{name} SinkFrames");
        let wake = def.wake.as_ref().unwrap_or_else(|| panic!("{name} wake"));
        assert_eq!(wake.interval, interval, "{name} wake interval");
        assert_eq!(wake.behind, 0, "{name} wake anchors at entity location");
    }
    assert!(config.animations.clips.iter().any(|c| c.name == "WAKE1"));
    assert!(compiled.symbols.template("ROBO").is_some());
    let robo = config
        .definition(compiled.symbols.template("ROBO").unwrap().0)
        .unwrap();
    assert_eq!(robo.wake.as_ref().unwrap().interval, 10);
}

#[test]
fn skirmish_pack_visuals_compile_for_retail_asset_profiles() {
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
        for def in ["TileResource_OreField", "TileResource_GemField"] {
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
        cursors::check(&config, &compiled.symbols, theater);
        mounts::check(&config, &compiled.symbols, theater);
        // The Lasher's turret includes the barrel. Discovery also sees an older,
        // separate gun in the archive, unlike the two independent mounts below.
        let id = compiled.symbols.template("LTNK").unwrap().0;
        let mounts: Vec<_> = config
            .layers(id)
            .iter()
            .filter(|item| item.turret_facing)
            .collect();
        assert_eq!(
            mounts.len(),
            1,
            "{theater} Lasher must have a single rotating part"
        );
        let gun = mounts[0];
        assert!(gun.visual.image.eq_ignore_ascii_case("ltnktur.vxl"));
        assert!(gun.visual.shadow && gun.pickable && !gun.visual.optional);
        assert!(gun.recoil.is_none());
        for tank in ["MTNK", "HTNK"] {
            let id = compiled.symbols.template(tank).unwrap().0;
            assert!(
                config
                    .layers(id)
                    .iter()
                    .any(|part| part.turret_facing && part.recoil.is_some())
            );
        }
        let power = compiled.symbols.ability("Structure_TogglePower").unwrap();
        for (i, def) in compiled.rules.templates().iter().enumerate() {
            let marker = config
                .layers(i as u32)
                .iter()
                .find(|l| l.name == "Layer_PowerIcon");
            assert_eq!(
                marker.is_some(),
                def.abilities.contains(&power),
                "template {i}"
            );
            if let Some(marker) = marker {
                assert_eq!(
                    marker.state.audience,
                    crate::visuals::config::building::Audience::Owner
                );
                assert_eq!(marker.visual.idle.frames, 7);
                assert!(!marker.pickable);
            }
        }
        assert_eq!(config.insignia.badges.len(), 2);
        assert_eq!(config.insignia.cycles.len(), 1);
        assert!(config.insignia.owner_marks.iter().all(Option::is_some));
        roster::check_structure_layers(&config, &compiled.symbols);
        roster::check_pip_coverage(&config, &compiled.symbols);
        assert_eq!(
            config.insignia.pips[&compiled.symbols.template("FV").unwrap().0].slots,
            1
        );
        for name in ["SHAD", "BFRT", "NABNKR", "HTK"] {
            let pip = &config.insignia.pips[&compiled.symbols.template(name).unwrap().0];
            assert_eq!((pip.empty, pip.slots), (Some(0), 5));
        }
        let style = config.tactical.as_ref().unwrap();
        assert_eq!(
            (style.names.len(), style.line_ticks, style.limit),
            (SKIRMISH_UNITS_AND_BUILDINGS.len() - 3, 25, 6)
        );
        // Standard ART. AMRADR shares GAAIRC, while the two depots differ.
        use crate::visuals::config::ShpDepthMode::{Building, Mounted};
        let mut mounted = [0; 2];
        let mut brackets = 0;
        for (&id, bar) in &config.insignia.health {
            if bar.bracket.is_some() {
                let height = compiled.rules.templates()[id as usize].collision_height;
                assert_eq!(
                    i64::from(bar.rise) * engine_math::TERRAIN_LEVEL_Q32,
                    height * crate::HEIGHT_STEP as i64,
                    "{theater} bracket for {id}"
                );
                brackets += 1;
            }
        }
        assert_eq!(brackets, 206, "{theater}");
        let mut offsets = BTreeMap::from([
            ("GAWEAP", [30, 15]),
            ("NAWEAP", [30, 15]),
            ("YAWEAP", [30, 15]),
            ("GAREFN", [25, 25]),
            ("NAREFN", [35, 10]),
            ("GACNST", [35, 10]),
            ("NACNST", [35, 10]),
            ("GAPILE", [3, -5]),
            ("GACSPH", [50, 0]),
            ("GAWEAT", [30, 15]),
            ("NATECH", [35, 10]),
            ("NAINDP", [5, -5]),
            ("YAREFN", [30, 15]),
            ("GAAIRC", [60, 30]),
            ("AMRADR", [60, 30]),
            ("GADEPT", [60, 30]),
            ("NADEPT", [65, 35]),
        ]);
        for def in config.defs.iter().flatten() {
            let Building(shape) = def.depth_mode else {
                continue;
            };
            let name = def.template_name.as_str();
            let expected = offsets.remove(name).unwrap_or_default();
            assert_eq!(shape.point_move, expected, "{theater} {name}");
            let layers = config.layers(def.template_id);
            if expected != [0, 0] {
                assert!(
                    layers.iter().any(|l| l.name == "Layer_BuildUp"),
                    "{theater} {name}"
                );
            }
            for layer in layers {
                let expected = if layer.name == "Layer_BuildUp" {
                    [0, 0]
                } else {
                    expected
                };
                if matches!(layer.visual.depth_mode, Mounted(..)) {
                    assert!(!layer.visual.writes_depth);
                    mounted[usize::from(matches!(
                        layer.visual.kind,
                        crate::visuals::VisualKind::Vxl { .. }
                    ))] += 1;
                }
                if let Some(depth) = layer.visual.depth_mode.alignment() {
                    assert_eq!(
                        depth.point_move, expected,
                        "{theater} {name} {}",
                        layer.name
                    );
                } else {
                    assert!(!matches!(
                        layer.name.as_str(),
                        "Layer_BuildUp" | "Layer_DamagedBody"
                    ));
                }
            }
        }
        for yard in ["GAYARD", "NAYARD", "YAYARD"] {
            let layers = config.layers(compiled.symbols.template(yard).unwrap().0);
            for name in ["Layer_Delivery", "Layer_DeliveryDamaged"] {
                let layer = layers.iter().find(|l| l.name == name).unwrap();
                assert_eq!(
                    layer.state.event,
                    Some(crate::visuals::config::building::Placement::Delivery),
                    "{theater} {yard}"
                );
            }
        }
        let airport = config.layers(compiled.symbols.template("CAAIRP").unwrap().0);
        for (name, ticks) in [
            ("Layer_Activity", 9),
            ("Layer_ActivityDamaged", 18),
            ("Layer_Flag", 3),
        ] {
            let layer = airport.iter().find(|l| l.name == name).unwrap();
            assert_eq!(
                layer.visual.idle.ticks_per_frame, ticks,
                "{theater} airport {name}"
            );
            assert!(layer.state.ticks_by_rate.is_none());
        }
        for name in ["E1", "E2", "INIT"] {
            let layers = config.layers(compiled.symbols.template(name).unwrap().0);
            for part in ["Layer_OpenCanopy", "Layer_FallCanopy"] {
                assert!(
                    layers.iter().any(|l| l.name == part),
                    "{theater} {name} {part}"
                );
            }
        }
        let layers = config.layers(compiled.symbols.template("YAGRND").unwrap().0);
        let notice = compiled.symbols.tag("Combat_GrinderStarted").unwrap();
        for name in ["Layer_Grinding", "Layer_GrindingDamaged"] {
            let layer = layers.iter().find(|l| l.name == name).unwrap();
            assert_eq!(
                layer.state.event,
                Some(crate::visuals::config::building::Placement::Notice(notice)),
                "{theater} YAGRND {name}"
            );
        }
        assert_eq!(mounted, [228, 8], "{theater} SHP/VXL building mounts");
        assert!(
            offsets.is_empty(),
            "{theater} missing building depth: {offsets:?}"
        );
        for name in ["ORCA", "BEAG"] {
            let id = compiled.symbols.template(name).unwrap();
            let visual = config.definition(id.0).unwrap();
            assert_eq!(visual.air_bands, Some([0, 0]), "{theater} {name}");
            let p = &config.insignia.pips[&id.0];
            assert_eq!((p.empty, p.slots), (None, 1));
        }
        assert!(config.rally.is_some());
        // The pack deliberately uses the standalone PSIWARN, not a cursor clip.
        let feedback = config.tactical.as_ref().unwrap();
        let impact = compiled.symbols.template("Superweapon_NukeBall").unwrap().0;
        assert!(feedback.locate_events.contains(&impact));
        assert!(!feedback.radar_events.contains(&impact));
        let warning = feedback.impact_warning.as_ref().unwrap();
        assert_eq!(warning.art.image, "psiwarn.shp");
        assert_eq!(warning.art.palette, "anim.pal");
        assert_eq!((warning.start, warning.frames, warning.ticks), (0, 15, 1));
        for name in SKIRMISH_UNITS_AND_BUILDINGS {
            let template = compiled.symbols.template(name).unwrap();
            assert!(config.definition(template.0).is_some(), "{theater} {name}");
            if !matches!(
                *name,
                "Maverick_Projectile" | "Maverick2_Projectile" | "Mig_Projectile"
            ) {
                assert!(style.names.contains_key(&template.0), "{theater} {name}");
            }
        }
        assert!(config.has_state_tints(), "{theater}");
        let styled = config.state_styles(compiled.symbols.template("HTNK").unwrap().0);
        assert_eq!(styled.len(), 5);
        assert!(styled.iter().all(|style| style.envelope.is_some()));
        for name in [
            "GACNST", "NACNST", "GAPOWR", "NAPOWR", "GAREFN", "NAREFN", "GAWEAP", "NAWEAP",
            "GAPILE", "NAHAND", "GAAIRC", "AMRADR", "NARADR", "GAPILL", "NALASR", "ATESLA",
            "TESLA",
        ] {
            let layers = config.layers(compiled.symbols.template(name).unwrap().0);
            let icon = layers
                .iter()
                .find(|l| l.name == "Layer_RepairIcon")
                .unwrap();
            assert_eq!(icon.visual.idle.frames, 7);
            assert_eq!(icon.visual.anchor, [27, 36]);
            if name == "GACNST" {
                // FIRE01 half-canvas plus the building lift minus ART point (-24, -1).
                let first = layers
                    .iter()
                    .find(|l| l.name == "LayerSet_Fires_0_0")
                    .unwrap();
                assert_eq!(first.visual.anchor, [45, 56]);
            }
            assert_eq!(
                icon.state.audience,
                crate::visuals::config::building::Audience::Allies
            );
            assert!(!icon.pickable);
            assert_eq!(
                layers.iter().any(|l| l.state.variant.is_some()),
                name != "GAPILL"
            );
        }
        for name in [
            "E1",
            "E1_FormDeployed",
            "E2",
            "ENGINEER",
            "SENGINEER",
            "YENGINEER",
        ] {
            let id = compiled.symbols.template(name).unwrap().0;
            assert_eq!(
                config.animations.by_key[&(
                    crate::visuals::config::animations::Trigger::EntityDestroyed,
                    id
                )]
                    .iter()
                    .filter(|&&i| config.animations.bindings[i].warhead.is_some())
                    .count(),
                28
            );
        }
        // A single independent blast applies to every warhead. A replacement
        // would suppress the detached descent before its first stage.
        let flyer = compiled.symbols.template("JUMPJET").unwrap().0;
        let animations = &config.animations;
        let [binding] = animations.by_key[&(
            crate::visuals::config::animations::Trigger::EntityDestroyed,
            flyer,
        )]
            .as_slice()
        else {
            panic!("{theater} expected one airborne death effect")
        };
        let blast = &animations.bindings[*binding];
        assert!(blast.warhead.is_none() && !blast.replaces_body);
        assert_eq!(blast.clips.len(), 1);
        assert_eq!(animations.clips[blast.clips[0]].name, "Anim_InfBlast");
        let sequence = config.definition(flyer).unwrap().infantry.as_ref().unwrap();
        assert_eq!(sequence.air_death_speed.unwrap().get(), 25);
        for (name, start, frames, ticks) in [
            ("AirDeathStart", 340, 8, 3),
            ("AirDeathFalling", 348, 1, 1),
            ("AirDeathFinish", 349, 6, 3),
        ] {
            let layout = sequence.layout(sequence.action(name).unwrap()).unwrap();
            assert_eq!(
                (
                    layout.start,
                    layout.frames,
                    layout.ticks_per_frame,
                    layout.facing_stride
                ),
                (start, frames, ticks, 0)
            );
        }
        for (cause, clip) in [
            ("Virus", "Anim_InfVirus"),
            ("VirusGas", "Anim_InfVirus"),
            ("DiskWH", "Anim_InfMelt"),
        ] {
            let warhead = compiled
                .symbols
                .iter()
                .find(|s| s.name == cause && s.kind == engine_schema::RuleKind::Warhead)
                .unwrap()
                .id;
            for (name, expected) in [
                ("E1", Some(clip)),
                ("SENGINEER", Some(clip)),
                ("JUMPJET", None),
                ("DOG", None),
                ("ADOG", None),
            ] {
                let entity = compiled.symbols.template(name).unwrap().0;
                let selected = config
                    .animations
                    .by_key
                    .get(&(
                        crate::visuals::config::animations::Trigger::EntityDestroyed,
                        entity,
                    ))
                    .into_iter()
                    .flatten()
                    .map(|&i| &config.animations.bindings[i])
                    .find(|b| b.replaces_body && b.warhead == Some(warhead))
                    .map(|b| config.animations.clips[b.clips[0]].name.as_str());
                assert_eq!(selected, expected, "{theater} {name} {cause}");
            }
        }
        for (names, expected) in [
            (
                "HTNK MTNK FV HTK AMCV SMCV CMIN HARV ORCA BEAG TNKD ROBO SREF BFRT TTNK APOC ZEP SCHP SHAD LTNK YTNK DISK PCV SMIN DTRUCK YAGRND",
                1,
            ),
            (
                "NACNST GAWEAP NAWEAP NARADR TESLA ATESLA NAPSIS NAPSYB GAPILE YABRCK AMRADR NAPOWR NADEPT NANRCT YAWEAP",
                2,
            ),
        ] {
            for name in names.split_ascii_whitespace() {
                let items = config.emitters(compiled.symbols.template(name).unwrap().0);
                let (burst, smoke): (Vec<_>, Vec<_>) =
                    items.iter().partition(|e| e.beam().is_some());
                assert_eq!(
                    burst.len(),
                    usize::from(matches!(name, "TTNK" | "TESLA")),
                    "{theater} {name}"
                );
                assert_eq!(smoke.len(), expected, "{theater} {name}");
                for item in smoke {
                    assert!(item.motion.as_ref().unwrap().animation.is_some());
                    assert_eq!(item.health_at_most, Some(50));
                    assert_eq!(item.variant.is_some(), expected == 2);
                }
            }
        }
        for name in [
            "E1", "E2", "GAPILL", "NALASR", "MGTK", "GAPOWR", "GACNST", "GAAIRC", "YAPOWR",
            "YACNST", "NAHAND", "NAREFN", "GAREFN", "YAREFN", "YATECH", "GAROBO",
        ] {
            assert!(
                config
                    .periodic_emitters(compiled.symbols.template(name).unwrap().0)
                    .is_empty(),
                "{theater} {name}"
            );
        }
        for name in ["E2", "FV", "ORCA", "BEAG"] {
            let id = compiled.symbols.template(name).unwrap().0;
            assert!(
                !config.definition(id).unwrap().fallback_flash,
                "{theater} {name}"
            );
        }
        for name in [
            "105mm_Projectile",
            "120mm_Projectile",
            "Combat_FlakGroundShell",
            "FlakGuyGun_Projectile",
            "CRFlakGuyGun_Projectile",
            "HYD_Primary_Projectile",
            "HoverMissile_Projectile",
            "Maverick_Projectile",
            "Maverick2_Projectile",
            "Mig_Projectile",
        ] {
            let template = compiled.symbols.template(name).unwrap();
            let visual = config.definition(template.0).unwrap();
            assert!(
                visual.impact.and_then(|v| v.shake).is_none(),
                "{theater} {name}"
            );
            if matches!(name, "105mm_Projectile" | "120mm_Projectile") {
                let light = visual.light.unwrap();
                let super::super::LightShape::Mask { curve, color } = light.shape else {
                    panic!("expected contact mask")
                };
                assert_eq!(color, [255; 3]);
                assert_eq!(light.ticks, 10);
                assert_eq!(curve[2], if name == "120mm_Projectile" { 22 } else { 21 });
            } else {
                assert!(visual.light.is_none(), "{theater} {name}");
            }
            assert!(visual.flash.is_none(), "{theater} {name}");
            assert_eq!(
                visual.trail.is_some(),
                matches!(
                    name,
                    "HoverMissile_Projectile"
                        | "Maverick_Projectile"
                        | "Maverick2_Projectile"
                        | "Mig_Projectile"
                ),
                "{theater} {name}"
            );
            if let Some(trail) = visual.trail {
                assert_eq!(trail.color, [216, 216, 255]);
                assert_eq!(trail.width, 1);
                assert_eq!(trail.ticks, 16);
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
    let expected = [
        [0xa2, 0x7c, 0xe9], // NeonBlue
        [0x8f, 0xfa, 0xe5], // LightBlue
        [0xfa, 0xee, 0x83], // Yellow
        [0x35, 0xbf, 0x73], // Green
        [0xb4, 0x6b, 0x2a], // Red
        [0x80, 0x80, 0x80], // Grey
    ];
    let extra: Vec<_> = (8..14).map(|i| *config.house_colors(i).unwrap()).collect();
    for (ramp, sample) in extra.iter().zip(expected) {
        let [first, ..] = ramp;
        assert_eq!([first.r, first.g, first.b], sample);
        assert!(ramp.windows(2).all(|pair| {
            let brightness = |v: &engine_assets::pal_file::Color| v.r.max(v.g).max(v.b);
            brightness(&pair[0]) > brightness(&pair[1])
        }));
    }
    config.apply_house_color_indices(&[1, 5, 8, 9, 10, 11, 12, 13]);
    assert_eq!(*config.house_colors(0).unwrap(), local);
    assert_eq!(*config.house_colors(1).unwrap(), ai);
    for (i, ramp) in extra.iter().enumerate() {
        assert_eq!(config.house_colors(i as u32 + 2), Some(ramp));
    }
}

mod retail;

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

mod attachments;

#[test]
fn skirmish_infantry_walk_uses_all_eight_authored_directions() {
    let compiled = skirmish_pack();
    let text = &VisualConfig::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/scenarios/skirmish-pack/visuals.ini"
    ))
    .unwrap();
    let config = VisualConfig::compile("v", text, &compiled.rules, &compiled.symbols).unwrap();
    for name in ["E1", "E2", "ENGINEER"] {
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

mod bindings;
mod gatling;
mod library;
