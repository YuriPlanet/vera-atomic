// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn sparse_resource_art_maps_amount_to_frames_and_validates_sources() {
    let compiled =
        compile_ini("rules.ini", "[TileResource:Ore]\nCapacity=2\nInterval=1\n").unwrap();
    let text = "[ResourceVisual:Ore]\nImage=ore.shp\nPalette=unit.pal\nStart=0\nFrames=4\n";
    let config =
        VisualConfig::compile("visual.ini", text, &compiled.rules, &compiled.symbols).unwrap();
    let source = Source(BTreeMap::from([
        ("ore.shp".into(), shp_frames(&[[1, 1]; 4])),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let first = assets
        .resolve_resource(&config, 0, 1, 2)
        .unwrap()
        .unwrap()
        .frame;
    let full = assets
        .resolve_resource(&config, 0, 2, 2)
        .unwrap()
        .unwrap()
        .frame;
    let single = assets
        .resolve_resource(&config, 0, 1, 1)
        .unwrap()
        .unwrap()
        .frame;
    assert!(!Arc::ptr_eq(&first, &full));
    assert!(Arc::ptr_eq(&full, &single));
    assert!(assets.resolve_resource(&config, 0, 0, 2).unwrap().is_none());
    assert!(assets.resolve_resource(&config, 1, 1, 2).unwrap().is_none());
    assert!(
        VisualConfig::compile(
            "visual.ini",
            &text.replace("Ore", "Absent"),
            &compiled.rules,
            &compiled.symbols
        )
        .is_err()
    );
    assert!(
        VisualConfig::compile(
            "visual.ini",
            &text.replace("Frames=4", "Frames=0"),
            &compiled.rules,
            &compiled.symbols
        )
        .is_err()
    );
    let invalid = VisualConfig::compile(
        "visual.ini",
        &text.replace("Frames=4", "Frames=5"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    assert!(VisualAssets::load(&invalid, &source, AssetLimits::default()).is_err());
}

#[test]
fn optional_shadow_uses_paired_half_as_transparent_dark_mask() {
    let compiled = compile_ini("rules.ini", "[Entity:Tank]\n").unwrap();
    let text =
        "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nShadow=yes\nIdle.Start=1\n";
    let config =
        VisualConfig::compile("visual.ini", text, &compiled.rules, &compiled.symbols).unwrap();
    let source = Source(BTreeMap::from([
        ("unit.shp".into(), shp_frames(&[[1, 1]; 4])),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let unit = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let first = assets
        .resolve_frame(&config, &unit, VisualPose::Idle { elapsed_frames: 0 })
        .unwrap();
    let mask = first.shadow.unwrap();
    assert_eq!(mask.rgba(), &[0, 0, 0, 128]);
    let again = assets
        .resolve_frame(&config, &unit, VisualPose::Idle { elapsed_frames: 0 })
        .unwrap();
    assert!(Arc::ptr_eq(&mask, &again.shadow.unwrap()));
    let overlap = VisualConfig::compile(
        "visual.ini",
        &text.replace("Idle.Start=1", "Idle.Start=2"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    assert!(VisualAssets::load(&overlap, &source, AssetLimits::default()).is_err());
    let odd = Source(BTreeMap::from([
        ("unit.shp".into(), shp_frames(&[[1, 1]; 3])),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    assert!(VisualAssets::load(&config, &odd, AssetLimits::default()).is_err());
}
