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
    assert_eq!(mask.rgba(), &[0, 0, 0, 255]);
    #[cfg(feature = "window")]
    assert!(mask.darken());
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

#[test]
fn resource_shadow_uses_paired_half_for_each_amount() {
    let compiled =
        compile_ini("rules.ini", "[TileResource:Ore]\nCapacity=2\nInterval=1\n").unwrap();
    let text =
        "[ResourceVisual:Ore]\nImage=ore.shp\nPalette=unit.pal\nStart=0\nFrames=2\nShadow=yes\n";
    let config =
        VisualConfig::compile("visual.ini", text, &compiled.rules, &compiled.symbols).unwrap();
    let source = Source(BTreeMap::from([
        ("ore.shp".into(), shp_frames(&[[1, 1]; 4])),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let low = assets.resolve_resource(&config, 0, 1, 2).unwrap().unwrap();
    let full = assets.resolve_resource(&config, 0, 2, 2).unwrap().unwrap();
    assert!(low.shadow.as_ref().unwrap().darken());
    assert!(full.shadow.as_ref().unwrap().darken());
    assert!(!Arc::ptr_eq(
        low.shadow.as_ref().unwrap(),
        full.shadow.as_ref().unwrap()
    ));
    assert!(
        VisualConfig::compile(
            "visual.ini",
            &text.replace("Shadow=yes", "Shadow=maybe"),
            &compiled.rules,
            &compiled.symbols
        )
        .is_err()
    );
}

#[test]
#[cfg(feature = "window")]
fn map_overlay_requires_the_paired_mask_but_skips_blank_shadows_in_the_scene() {
    let rules = rules();
    let text = "[MapOverlayVisual:Span]\nImage=deck.shp\nPalette=iso.pal\nFrames=1\nShadow=yes\n";
    let cfg = VisualConfig::compile("v", text, &rules.rules, &rules.symbols).unwrap();
    let load = |sheet| {
        let source = Source(BTreeMap::from([
            ("deck.shp".into(), sheet),
            ("iso.pal".into(), vec![1; 768]),
        ]));
        VisualAssets::load(&cfg, &source, AssetLimits::default())
    };
    assert!(load(shp_frames(&[[1, 1]])).is_err());
    for visible in [false, true] {
        let mut sheet = shp_frames(&[[1, 1]; 2]);
        *sheet.last_mut().unwrap() = u8::from(visible);
        let mut bank = load(sheet).unwrap();
        let mask = bank
            .resolve_overlay_frames(&cfg, "Span", 0)
            .unwrap()
            .unwrap()
            .shadow
            .unwrap();
        assert_eq!(mask.rgba()[3] != 0, visible);
        let drawn = bank.resolve_map_overlay(&cfg, "Span", 0).unwrap().unwrap();
        assert_eq!(drawn.shadow.is_some(), visible);
        assert_ne!(drawn.frame.rgba()[3], 0);
    }
}

#[test]
fn empty_paired_ground_shadow_uses_only_an_authored_fallback() {
    let compiled = compile_ini("rules.ini", "[Entity:Tank]\n").unwrap();
    let text = "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nShadow=yes\nShadowImage=infshdw.shp\nShadowFrame=1\n";
    let unit = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let mut transparent = shp_frames(&[[1, 1]; 2]);
    *transparent.last_mut().unwrap() = 0;
    for body in [shp_frames(&[[1, 1], [0, 0]]), transparent] {
        let source = Source(BTreeMap::from([
            ("unit.shp".into(), body),
            ("infshdw.shp".into(), shp_frames(&[[1, 1], [2, 1]])),
            ("unit.pal".into(), vec![0; 768]),
        ]));
        let config = VisualConfig::compile("v", text, &compiled.rules, &compiled.symbols).unwrap();
        let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
        let shadow = assets
            .resolve_frame(&config, &unit, pose)
            .unwrap()
            .shadow
            .unwrap();
        assert_eq!(shadow.width, 2);
        assert!(
            shadow
                .rgba()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] != 0)
        );
        assert!(Arc::ptr_eq(
            &shadow,
            &assets
                .resolve_frame(&config, &unit, pose)
                .unwrap()
                .shadow
                .unwrap()
        ));
        let no_fallback = VisualConfig::compile(
            "v",
            &text.replace("ShadowImage=infshdw.shp\nShadowFrame=1\n", ""),
            &compiled.rules,
            &compiled.symbols,
        )
        .unwrap();
        let blank = assets
            .resolve_frame(&no_fallback, &unit, pose)
            .unwrap()
            .shadow
            .unwrap();
        assert!(
            blank
                .rgba()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 0)
        );
    }
}

#[test]
fn independent_air_shadow_uses_authored_frame_and_ground_keeps_paired_frame() {
    let compiled = compile_ini("rules.ini", "[Entity:Tank]\n").unwrap();
    let text = "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nShadow=yes\nShadowImage=INFSHDW.SHP\nShadowFrame=1\n";
    let config =
        VisualConfig::compile("visual.ini", text, &compiled.rules, &compiled.symbols).unwrap();
    let source = Source(BTreeMap::from([
        ("unit.shp".into(), shp_frames(&[[1, 1]; 2])),
        ("infshdw.shp".into(), shp_frames(&[[1, 1], [2, 1]])),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let mut unit = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let ground = assets
        .resolve_frame(&config, &unit, pose)
        .unwrap()
        .shadow
        .unwrap();
    unit.layer = Layer::Air;
    let air = assets
        .resolve_frame(&config, &unit, pose)
        .unwrap()
        .shadow
        .unwrap();
    assert_eq!((ground.width, air.width), (1, 2));
    assert!(Arc::ptr_eq(
        &air,
        &assets
            .resolve_frame(&config, &unit, pose)
            .unwrap()
            .shadow
            .unwrap()
    ));
    let invalid = VisualConfig::compile(
        "visual.ini",
        &text.replace("ShadowFrame=1", "ShadowFrame=2"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    assert!(VisualAssets::load(&invalid, &source, AssetLimits::default()).is_err());
    let independent = VisualConfig::compile(
        "visual.ini",
        &text.replace("Shadow=yes", "Shadow=no"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let mut standalone = VisualAssets::load(&independent, &source, AssetLimits::default()).unwrap();
    assert!(
        standalone
            .resolve_frame(&independent, &unit, pose)
            .unwrap()
            .shadow
            .is_some()
    );
    unit.layer = Layer::Ground;
    assert!(
        standalone
            .resolve_frame(&independent, &unit, pose)
            .unwrap()
            .shadow
            .is_none()
    );
}

#[test]
fn density_and_surface_select_independent_resource_frames() {
    let rules = compile_ini("r", "[TileResource:Ore]\nCapacity=12\nInterval=1\n").unwrap();
    let text = "[ResourceVisual:Ore]\nImages=a,b\nSlopeImages=c,d,e,f\nPalette=p\nFrames=12\n";
    let cfg = VisualConfig::compile("v", text, &rules.rules, &rules.symbols).unwrap();
    let mut data = BTreeMap::from([("p".into(), vec![0; 768])]);
    for image in ["a", "b", "c", "d", "e", "f"] {
        data.insert(image.into(), shp_frames(&[[1, 1]; 12]));
    }
    let mut assets = VisualAssets::load(&cfg, &Source(data), AssetLimits::default()).unwrap();
    let set = cfg.resources[0].as_ref().unwrap();
    assert_eq!(set.index([1, 2], 0), 0);
    assert_eq!(set.index([1, 3], 0), 1);
    for slope in 1..=4 {
        assert_eq!(set.index([2, 3], slope), 1 + usize::from(slope));
        for n in 1..=12 {
            let art = assets
                .resolve_resource_at(&cfg, 0, n, 12, [2, 3], slope)
                .unwrap()
                .unwrap();
            assert_eq!(art.frame_index, (n - 1) as u32);
        }
    }
    for invalid in [
        text.replace("e,f", "e"),
        text.replace("Images=a", "Image=a\nImages=a"),
    ] {
        assert!(VisualConfig::compile("v", &invalid, &rules.rules, &rules.symbols).is_err());
    }
}
