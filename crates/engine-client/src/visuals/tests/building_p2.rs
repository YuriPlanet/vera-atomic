// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn building_body_clamps_reachable_frames_and_checks_clamped_pixels() {
    let c = compile_ini("rules", "[Entity:B]\n").unwrap();
    let config = |start: u32, shadow: bool| {
        VisualConfig::compile("visuals", &format!("[Visual:B]\nKind=SHP\nImage=b.shp\nPalette=p.pal\nBodyHalf=yes\nIdle.Start={start}\nShadow={}\n", if shadow { "yes" } else { "no" }), &c.rules, &c.symbols).unwrap()
    };
    let source = |sizes: &[[u16; 2]]| {
        Source(BTreeMap::from([
            ("b.shp".into(), shp_frames(sizes)),
            ("p.pal".into(), vec![0; 768]),
        ]))
    };
    let late = config(99, false);
    let mut assets =
        VisualAssets::load(&late, &source(&[[1, 1]; 6]), AssetLimits::default()).unwrap();
    let entity = entity(c.symbols.template("B").unwrap().0, false);
    let expected = config(2, false);
    let late_frame = assets
        .resolve_frame(&late, &entity, VisualPose::Idle { elapsed_frames: 0 })
        .unwrap();
    let final_front = assets
        .resolve_frame(&expected, &entity, VisualPose::Idle { elapsed_frames: 0 })
        .unwrap();
    assert!(Arc::ptr_eq(&late_frame.frame, &final_front.frame));
    assert!(VisualAssets::load(&late, &source(&[[1, 1]]), AssetLimits::default()).is_ok());
    assert!(VisualAssets::load(&late, &source(&[]), AssetLimits::default()).is_err());
    let oversized_front = source(&[[1, 1], [513, 512], [1, 1], [1, 1]]);
    assert!(VisualAssets::load(&late, &oversized_front, AssetLimits::default()).is_err());
    let oversized_shadow = source(&[[1, 1], [1, 1], [1, 1], [513, 512]]);
    assert!(
        VisualAssets::load(&config(99, true), &oversized_shadow, AssetLimits::default()).is_err()
    );
}

#[test]
fn building_shape_width_uses_actual_min_and_max_x() {
    let source = Source(BTreeMap::from([
        ("b.shp".into(), shp_frames(&[[1, 1]])),
        ("p.pal".into(), vec![0; 768]),
    ]));
    for (footprint, uses_shape) in [
        ("Offset(-3,0),Offset(0,0),Offset(3,0)", true),
        ("Offset(-3,0),Offset(0,0),Offset(4,0)", false),
    ] {
        let c = compile_ini("rules", &format!("[Entity:B]\nFootprint={footprint}\n")).unwrap();
        let config = VisualConfig::compile(
            "visuals",
            "[Visual:B]\nKind=SHP\nImage=b.shp\nPalette=p.pal\nDepthMode=Building\n",
            &c.rules,
            &c.symbols,
        )
        .unwrap();
        let result = VisualAssets::load(&config, &source, AssetLimits::default());
        assert_eq!(result.is_err(), uses_shape, "{footprint}");
    }
}

#[test]
fn synced_layer_checks_replacement_frames_and_shadow_at_load() {
    let c = compile_ini("rules", "[Entity:B]\n").unwrap();
    let ini = "[Visual:B]\nKind=SHP\nImage=b.shp\nPalette=p.pal\nBodyHalf=yes\nIdle.Frames=3\n\
[Layer:B:Bib]\nKind=SHP\nImage=bib.shp\nPalette=p.pal\nShadow=yes\nFrameSync=Body\n\
[Layer:B:Build]\nKind=SHP\nImage=build.shp\nPalette=p.pal\nIdle.Start=4\nRole=ReplaceBody\n";
    let config = VisualConfig::compile("visuals", ini, &c.rules, &c.symbols).unwrap();
    let source = |count| {
        Source(BTreeMap::from([
            ("b.shp".into(), shp_frames(&[[1, 1]; 6])),
            ("build.shp".into(), shp_frames(&[[1, 1]; 5])),
            ("bib.shp".into(), shp_frames(&vec![[1, 1]; count])),
            ("p.pal".into(), vec![0; 768]),
        ]))
    };
    assert!(VisualAssets::load(&config, &source(8), AssetLimits::default()).is_ok());
    assert!(VisualAssets::load(&config, &source(10), AssetLimits::default()).is_ok());
    assert!(VisualAssets::load(&config, &source(7), AssetLimits::default()).is_err());
    for bad in [1, 5] {
        let mut sizes = [[1, 1]; 8];
        sizes[bad] = [513, 512];
        let mut source = source(8);
        source.0.insert("bib.shp".into(), shp_frames(&sizes));
        assert!(VisualAssets::load(&config, &source, AssetLimits::default()).is_err());
    }
    let disjoint = ini.replace("Idle.Frames=3", "Idle.Start=2\nIdle.Frames=1");
    let disjoint = VisualConfig::compile("visuals", &disjoint, &c.rules, &c.symbols).unwrap();
    for bad in [0, 4] {
        let mut sizes = [[1, 1]; 8];
        sizes[bad] = [513, 512];
        let mut source = source(8);
        source.0.insert("bib.shp".into(), shp_frames(&sizes));
        assert!(VisualAssets::load(&disjoint, &source, AssetLimits::default()).is_ok());
    }
    let bad = ini.replace("FrameSync=Body", "FrameSync=Body\nPlayback=Once");
    assert!(
        VisualConfig::compile("visuals", &bad, &c.rules, &c.symbols)
            .unwrap_err()
            .to_string()
            .contains("Playback")
    );
    for field in [
        "Order=Behind",
        "Pickable=yes",
        "Facing=Turret",
        "DepthMode=Flat",
        "DepthBias=10",
        "DepthOffset=1",
        "Recoil.Ticks=2",
    ] {
        let bad = ini.replace("Role=ReplaceBody", &format!("Role=ReplaceBody\n{field}"));
        let error = VisualConfig::compile("visuals", &bad, &c.rules, &c.symbols)
            .unwrap_err()
            .to_string();
        assert!(error.contains(field.split('=').next().unwrap()), "{error}");
    }
}

#[test]
fn layer_count_supports_64_and_rejects_65_with_line() {
    let c = compile_ini("rules", "[Entity:B]\n").unwrap();
    let mut ini = "[Visual:B]\nKind=SHP\nImage=b.shp\nPalette=p.pal\n".to_owned();
    for index in 0..64 {
        ini.push_str(&format!(
            "[Layer:B:Part{index}]\nKind=SHP\nImage=b.shp\nPalette=p.pal\n"
        ));
    }
    let config = VisualConfig::compile("visuals.ini", &ini, &c.rules, &c.symbols).unwrap();
    assert_eq!(config.layers(c.symbols.template("B").unwrap().0).len(), 64);
    ini.push_str("[Layer:B:Part64]\nKind=SHP\nImage=b.shp\nPalette=p.pal\n");
    let error = VisualConfig::compile("visuals.ini", &ini, &c.rules, &c.symbols).unwrap_err();
    assert!(error.to_string().contains("64 layers"));
    assert!(error.line > 0);
}

#[test]
fn synchronized_and_idle_only_clips_reject_ignored_fields() {
    let c = compile_ini("rules", "[Entity:B]\n").unwrap();
    let primary = "[Visual:B]\nKind=SHP\nImage=b.shp\nPalette=p.pal\n";
    let layer = "[Layer:B:Part]\nKind=SHP\nImage=b.shp\nPalette=p.pal\n";
    for extra in [
        "FrameSync=Body\nIdle.Frames=2\n",
        "FrameSync=Body\nSequence=S\n",
        "Playback=Once\nMove.Start=2\n",
        "Playback=Reverse\nFire.Start=2\n",
        "Pause.Tag=B\nMove.Start=2\n",
    ] {
        let text = format!("{primary}{layer}{extra}[Sequence:S]\nIdle.Start=0\nMove.Start=1\n");
        let error = VisualConfig::compile("visuals.ini", &text, &c.rules, &c.symbols).unwrap_err();
        assert!(error.line > 0, "{extra}");
    }
    for extra in ["Playback=Once\nSequence=S\n", "Pause.Tag=B\nSequence=S\n"] {
        let text = format!("{primary}{layer}{extra}[Sequence:S]\nIdle.Start=0\nMove.Start=1\n");
        assert!(VisualConfig::compile("visuals.ini", &text, &c.rules, &c.symbols).is_err());
    }
    let sync = format!("{primary}{layer}FrameSync=Body\n");
    assert!(
        VisualConfig::compile(
            "visuals.ini",
            &sync.replace("[Visual:B]", "[Visual:B]\nBodyTurnPerTick=1"),
            &c.rules,
            &c.symbols
        )
        .is_ok()
    );
    let multi = sync.replace(
        "[Visual:B]",
        "[Visual:B]\nBodyTurnPerTick=1\nIdle.Facings=2",
    );
    assert!(VisualConfig::compile("visuals.ini", &multi, &c.rules, &c.symbols).is_err());
    let multi_replacement = sync.replace("[Visual:B]", "[Visual:B]\nBodyTurnPerTick=1")
        + "[Layer:B:Replacement]\nKind=SHP\nImage=b.shp\nPalette=p.pal\nRole=ReplaceBody\nIdle.Facings=2\n";
    assert!(
        VisualConfig::compile("visuals.ini", &multi_replacement, &c.rules, &c.symbols).is_err()
    );
}
