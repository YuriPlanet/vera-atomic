// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn config(text: &str) -> Result<VisualConfig, crate::visuals::VisualError> {
    let rules = compile_ini("rules.ini", "").unwrap();
    VisualConfig::compile("visuals.ini", text, &rules.rules, &rules.symbols)
}

fn mask_shp() -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [0_u16, 3, 2, 1, 1, 0, 2, 2] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[0; 12]);
    bytes.extend_from_slice(&32_u32.to_le_bytes());
    bytes.extend_from_slice(&[0, 16, 254, 127]);
    bytes
}

#[test]
fn ini_smooth_fog_and_terrain_light_are_independent() {
    let base = config("").unwrap();
    assert!(!base.fog_visual().smooth_edges && !base.light_detail.smooth_terrain);
    for (fog, planned_fog) in [("yes", true), ("no", false)] {
        for (light, planned_light) in [("yes", true), ("no", false)] {
            let visual = config(&format!(
                "[FogOfWar]\nSmoothEdges={fog}\n[LightDetail]\nSmoothTerrain={light}\n"
            ))
            .unwrap();
            assert_eq!(visual.fog_visual().smooth_edges, planned_fog);
            assert_eq!(visual.light_detail.smooth_terrain, planned_light);
        }
    }
    for ini in [
        "[FogOfWar]\nSmoothEdges=1",
        "[LightDetail]\nSmoothTerrain=maybe",
    ] {
        assert!(config(ini).is_err());
    }
}

#[test]
fn fog_visual_configuration_has_strict_defaults_and_ranges() {
    let default = config("").unwrap();
    assert_eq!(default.fog_visual().shroud_color, [0, 0, 0]);
    assert_eq!(default.fog_visual().fog_opacity, 0.5);
    assert_eq!(default.radar_offline(), [16, 24, 32, 255]);
    let authored = config("[FogOfWar]\nShroudColor=102030\nFogOpacity=0.25\nRadarOfflineColor=405060\nShroudImage=a.shp\nFogImage=b.shp\n").unwrap();
    assert_eq!(authored.fog_visual().shroud_color, [16, 32, 48]);
    assert_eq!(authored.fog_visual().fog_opacity, 0.25);
    assert_eq!(authored.radar_offline(), [64, 80, 96, 255]);
    let moved = config("; harmless comment\n[FogOfWar]\nFogImage=b.shp\nShroudImage=a.shp\nRadarOfflineColor=405060\nFogOpacity=0.25\nShroudColor=102030\n").unwrap();
    assert_eq!(
        authored, moved,
        "diagnostic locations are not runtime configuration"
    );
    for text in [
        "FogOpacity=NaN",
        "FogOpacity=-0.1",
        "FogOpacity=1.1",
        "ShroudColor=NOPE",
        "RadarOfflineColor=000",
        "ShroudImage=",
        "Typo=1",
    ] {
        assert!(config(&format!("[FogOfWar]\n{text}\n")).is_err(), "{text}");
    }
    assert!(config("[FogOfWar]\n[FogOfWar]\n").is_err());
    assert!(config("[FogOfWar]\nFogOpacity=0\n").is_ok());
    assert!(config("[FogOfWar]\nFogOpacity=1\n").is_ok());
}

#[test]
fn fog_art_requires_a_shp_extension_at_the_authored_line() {
    for key in ["ShroudImage", "FogImage"] {
        for value in ["rulesmd.ini", "mask", "mask.shp.ini"] {
            let error = config(&format!(
                "; comment\n[FogOfWar]\nFogOpacity=0.5\n{key}={value}\n"
            ))
            .unwrap_err();
            assert_eq!(
                (error.source.as_str(), error.section.as_str(), error.line),
                ("visuals.ini", "FogOfWar", 4)
            );
            assert!(
                error.message.contains(key) && error.message.contains(".shp"),
                "{error}"
            );
        }
        let name = "ART/Mask.ShP";
        let valid = config(&format!("[FogOfWar]\n{key}={name}\n")).unwrap();
        let actual = if key == "FogImage" {
            &valid.fog_visual().fog_image
        } else {
            &valid.fog_visual().shroud_image
        };
        assert_eq!(actual.as_deref(), Some(name));
    }
}

#[test]
fn fog_masks_preserve_raw_brightness_offsets_and_share_budget() {
    let config = config("[FogOfWar]\nShroudImage=mask.shp\nFogImage=MASK.SHP\n").unwrap();
    let source = Source(BTreeMap::from([("mask.shp".into(), mask_shp())]));
    let assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let shroud = assets.shroud_mask().unwrap();
    let fog = assets.fog_mask().unwrap();
    assert!(Arc::ptr_eq(shroud, fog));
    assert_eq!((shroud.width, shroud.height), (3, 2));
    assert_eq!(&*shroud.frames[0], &[254, 0, 16, 254, 254, 127]);
    let limits = AssetLimits {
        max_decoded_pixels: 9,
        ..Default::default()
    };
    let error = VisualAssets::load(&config, &source, limits).err().unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str(), error.line),
        ("visuals.ini", "FogOfWar", 2)
    );
    assert!(error.message.contains("budget"));
}

#[test]
fn missing_or_malformed_explicit_masks_report_authored_line() {
    for (source, message) in [
        (Source(BTreeMap::new()), "not found"),
        (
            Source(BTreeMap::from([("bad.shp".into(), vec![0; 3])])),
            "header",
        ),
    ] {
        let config = config("[FogOfWar]\nFogImage=bad.shp\n").unwrap();
        let error = VisualAssets::load(&config, &source, AssetLimits::default())
            .err()
            .unwrap();
        assert_eq!(
            (error.source.as_str(), error.section.as_str(), error.line),
            ("visuals.ini", "FogOfWar", 2)
        );
        assert!(error.message.to_lowercase().contains(message), "{error}");
    }
}

#[test]
#[ignore = "reads installed retail archives from VERA_ASSET_ROOT"]
fn retail_shroud_and_fog_masks_decode_through_visual_assets() {
    let root = std::path::PathBuf::from(
        std::env::var_os("VERA_ASSET_ROOT").expect("retail asset directory"),
    );
    let source = crate::app::retail::open_visual_sources(&root).unwrap();
    let config = config("[FogOfWar]\nShroudImage=shroud.shp\nFogImage=fog.shp\n").unwrap();
    let assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    for mask in [assets.shroud_mask().unwrap(), assets.fog_mask().unwrap()] {
        assert!(!mask.frames.is_empty());
        assert!(mask.width > 0 && mask.height > 0);
        assert!(
            mask.frames
                .iter()
                .all(|frame| frame.len() == (mask.width * mask.height) as usize)
        );
    }
}
