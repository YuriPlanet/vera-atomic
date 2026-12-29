// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Source, entity, rules, shp, shp_frames, two_frame_shp};
use crate::visuals::{AssetLimits, VisualAssets, VisualConfig, VisualPose};
use engine_schema::compile_ini;
use std::{collections::BTreeMap, sync::Arc};

#[test]
fn shp_frame_direction_remains_floor_quantized() {
    let compiled = rules();
    let ini = "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nIdle.Facings=8\n";
    let config = VisualConfig::compile("v", ini, &compiled.rules, &compiled.symbols).unwrap();
    let source = Source(BTreeMap::from([
        ("unit.shp".into(), shp_frames(&[[1, 1]; 8])),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let mut tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    for (facing, expected) in [(0, 0), (4096, 0), (8191, 0), (8192, 1), (65535, 7)] {
        tank.facing = facing;
        assert_eq!(
            assets
                .resolve_frame(&config, &tank, pose)
                .unwrap()
                .frame_index,
            expected
        );
    }
}

#[test]
fn named_warhead_selects_death_layout_with_default_fallback() {
    let compiled = compile_ini(
        "rules.ini",
        "[Warhead:Fire]\n[Warhead:Other]\n[Entity:Tank]\n",
    )
    .unwrap();
    let text = "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nSequence=Default\nDeathWarhead.Fire=Burn\n\
        [Sequence:Default]\nInfDeath.Start=1\nInfDeath.Frames=2\n\
        [Sequence:Burn]\nInfDeath.Start=3\nInfDeath.Frames=3\nInfDeath.Ticks=2\n";
    let config =
        VisualConfig::compile("visuals.ini", text, &compiled.rules, &compiled.symbols).unwrap();
    let def = config
        .definition(compiled.symbols.template("Tank").unwrap().0)
        .unwrap();
    let id = compiled
        .symbols
        .iter()
        .find(|s| s.kind == engine_schema::RuleKind::Warhead && s.name == "Fire")
        .unwrap()
        .id;
    assert_eq!(def.death_layout(Some(id)).unwrap().start, 3);
    assert_eq!(def.death_duration_for(Some(id)), Some(6));
    assert_eq!(def.death_layout(None).unwrap().start, 1);
    assert_eq!(def.death_layout(Some(u32::MAX)).unwrap().start, 1);
    let source = Source(BTreeMap::from([
        ("unit.shp".into(), shp_frames(&[[1, 1]; 6])),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let unit = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let default = assets
        .resolve_frame(&config, &unit, VisualPose::Death { elapsed_frames: 0 })
        .unwrap();
    let fire = assets
        .resolve_frame(
            &config,
            &unit,
            VisualPose::DeathByWarhead {
                elapsed_frames: 0,
                warhead: Some(id),
            },
        )
        .unwrap();
    let fallback = assets
        .resolve_frame(
            &config,
            &unit,
            VisualPose::DeathByWarhead {
                elapsed_frames: 0,
                warhead: Some(u32::MAX),
            },
        )
        .unwrap();
    assert!(!Arc::ptr_eq(&default.frame, &fire.frame));
    assert!(Arc::ptr_eq(&default.frame, &fallback.frame));
    assert!(
        VisualConfig::compile(
            "visuals.ini",
            &text.replace("DeathWarhead.Fire", "DeathWarhead.Missing"),
            &compiled.rules,
            &compiled.symbols
        )
        .is_err()
    );
    assert!(
        VisualConfig::compile(
            "visuals.ini",
            &text.replace("DeathWarhead.Fire=Burn", "DeathWarhead.Fire=Missing"),
            &compiled.rules,
            &compiled.symbols
        )
        .is_err()
    );
}

#[test]
fn shared_shadow_and_body_validate_reachable_frames_in_either_load_order() {
    let compiled = compile_ini("rules.ini", "[Entity:First]\n[Entity:Second]\n").unwrap();
    assert!(
        compiled.symbols.template("First").unwrap().0
            < compiled.symbols.template("Second").unwrap().0
    );
    let source = Source(BTreeMap::from([
        ("owner.shp".into(), shp_frames(&[[1, 1]])),
        ("shared.shp".into(), shp_frames(&[[1, 1], [513, 512]])),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    for (shadow_owner, body_owner) in [("First", "Second"), ("Second", "First")] {
        let text = format!(
            "[Visual:{shadow_owner}]\nKind=SHP\nImage=owner.shp\nPalette=unit.pal\nShadowImage=SHARED.SHP\nShadowFrame=0\n\
             [Visual:{body_owner}]\nKind=SHP\nImage=shared.shp\nPalette=unit.pal\nIdle.Start=1\n"
        );
        let compile = |text: &str| {
            VisualConfig::compile("visual.ini", text, &compiled.rules, &compiled.symbols).unwrap()
        };
        let bad = compile(&text);
        let failure = match VisualAssets::load(&bad, &source, AssetLimits::default()) {
            Ok(_) => panic!("oversized reachable body frame was accepted"),
            Err(error) => error,
        };
        assert!(
            failure
                .message
                .contains("frame 1 exceeds frame pixel budget"),
            "{failure:?}"
        );

        // The oversized frame is harmless when neither user can reach it;
        // a shared asset is also charged only once against the decode budget.
        let valid = compile(&text.replace("Idle.Start=1", "Idle.Start=0"));
        let limits = AssetLimits {
            max_decoded_pixels: 1 + 1 + 513 * 512,
            ..Default::default()
        };
        assert!(VisualAssets::load(&valid, &source, limits).is_ok());
    }
}

#[test]
fn extreme_shp_frame_ranges_are_checked_before_loading() {
    let compiled = rules();
    let source = Source(BTreeMap::from([
        ("tank.shp".into(), shp()),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    for layout in [
        "Idle.Start=4294967295\n",
        "Idle.Start=1\nIdle.Frames=4294967295\n",
    ] {
        let text = format!("[Visual:Tank]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\n{layout}");
        let config = VisualConfig::compile("v", &text, &compiled.rules, &compiled.symbols).unwrap();
        assert!(VisualAssets::load(&config, &source, AssetLimits::default()).is_err());
    }
    for layout in [
        "Idle.Start=4294967295\nIdle.Frames=2\n",
        "Idle.Start=1\nIdle.Facings=2\nIdle.Stride=4294967295\n",
    ] {
        let text = format!("[Visual:Tank]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\n{layout}");
        assert!(VisualConfig::compile("v", &text, &compiled.rules, &compiled.symbols).is_err());
    }
}

#[test]
fn configured_shp_depth_is_in_the_cached_sprite_frame() {
    let compiled = rules();
    let text = "[Visual:Tank]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\nAnchor=2,3\n[Visual:Plan]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\nAnchor=2,3\nDepthMode=Flat\nDepthBias=30\n";
    let config = VisualConfig::compile("v", text, &compiled.rules, &compiled.symbols).unwrap();
    let source = Source(BTreeMap::from([
        ("tank.shp".into(), shp()),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let plan = entity(compiled.symbols.template("Plan").unwrap().0, false);
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let vertical = assets.resolve_frame(&config, &tank, pose).unwrap();
    let flat = assets.resolve_frame(&config, &plan, pose).unwrap();
    assert!(!Arc::ptr_eq(&vertical.frame, &flat.frame));
    assert_eq!(vertical.frame.depth()[1], -1.0);
    assert_eq!(vertical.frame.depth()[2], -1.0);
    assert_eq!(flat.frame.depth()[1], 30.0);
    assert_eq!(flat.frame.depth()[2], 30.0);
    assert!(flat.frame.depth()[0].is_infinite() && flat.frame.depth()[0].is_sign_negative());
    assert!(Arc::ptr_eq(
        &flat.frame,
        &assets.resolve_frame(&config, &plan, pose).unwrap().frame
    ));
    let changed = VisualConfig::compile(
        "v",
        &text.replace("DepthBias=30", "DepthBias=-3"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    assert!(assets.resolve_frame(&changed, &plan, pose).is_err());
    let mut negative_assets =
        VisualAssets::load(&changed, &source, AssetLimits::default()).unwrap();
    assert_eq!(
        negative_assets
            .resolve_frame(&changed, &plan, pose)
            .unwrap()
            .frame
            .depth()[1],
        -3.0
    );
}

#[test]
fn ground_shp_depth_follows_rows_with_bias_and_keeps_transparency() {
    let compiled = rules();
    let text = "[Visual:Tank]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\nAnchor=2,3\n[Layer:Tank:Bib]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\nAnchor=2,3\nDepthMode=Ground\nDepthBias=2\n[Layer:Tank:BibCopy]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\nAnchor=2,3\nDepthMode=Ground\nDepthBias=2\n";
    let config = VisualConfig::compile("v", text, &compiled.rules, &compiled.symbols).unwrap();
    let source = Source(BTreeMap::from([
        ("tank.shp".into(), shp()),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let body = assets.resolve_frame(&config, &tank, pose).unwrap();
    let ground = assets.resolve_layer(&config, &tank, 0, pose).unwrap();
    let copy = assets.resolve_layer(&config, &tank, 1, pose).unwrap();
    assert!(!Arc::ptr_eq(&body.frame, &ground.frame));
    assert!(Arc::ptr_eq(&ground.frame, &copy.frame));
    assert_eq!((ground.frame.offset_x, ground.frame.offset_y), (-1, -2));
    assert_eq!(ground.frame.depth()[1], 0.5);
    assert_eq!(ground.frame.depth()[2], 1.5);
    assert!(ground.frame.depth()[0].is_infinite() && ground.frame.depth()[0].is_sign_negative());
    for changed in [
        text.replace("DepthMode=Ground", "DepthMode=Flat"),
        text.replace("DepthBias=2", "DepthBias=3"),
        text.replace("Anchor=2,3", "Anchor=2,4"),
        text.replace("Image=tank.shp", "Image=other.shp"),
        text.replace("Palette=unit.pal", "Palette=other.pal"),
    ] {
        let changed =
            VisualConfig::compile("v", &changed, &compiled.rules, &compiled.symbols).unwrap();
        assert!(assets.resolve_layer(&changed, &tank, 0, pose).is_err());
    }
    let changed = VisualConfig::compile(
        "v",
        &text
            .replace("tank.shp", "TANK.SHP")
            .replace("unit.pal", "UNIT.PAL"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    assert!(Arc::ptr_eq(
        &ground.frame,
        &assets
            .resolve_layer(&changed, &tank, 0, pose)
            .unwrap()
            .frame
    ));
    let added = VisualConfig::compile(
        "v",
        &(text.to_owned() + "[Layer:Tank:Extra]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\n"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    assert!(assets.resolve_layer(&added, &tank, 2, pose).is_err());
}

#[test]
fn sprite_cache_reuses_frames_and_remaps_only_house_colors() {
    let compiled = rules();
    let colors = |value: &str| vec![value; 16].join(",");
    let text = format!(
        "[Visual:Tank]\nKind=SHP\nImage=TANK.SHP\nPalette=UNIT.PAL\nAnchor=2,3\nRemap=House\n[Visual:Plan]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\nAnchor=2,3\nRemap=House\n[House:0]\nColors={}\n[House:1]\nColors={}\n",
        colors("ff0000"),
        colors("00ff00")
    );
    let config = VisualConfig::compile("v", &text, &compiled.rules, &compiled.symbols).unwrap();
    let template = compiled.symbols.template("Tank").unwrap().0;
    let source = Source(BTreeMap::from([
        ("tank.shp".into(), shp()),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let mut e = entity(template, false);
    let first = assets
        .resolve_frame(&config, &e, VisualPose::Idle { elapsed_frames: 0 })
        .unwrap();
    let repeated = assets
        .resolve_frame(&config, &e, VisualPose::Idle { elapsed_frames: 0 })
        .unwrap();
    assert!(Arc::ptr_eq(&first.frame, &repeated.frame));
    let plan = entity(compiled.symbols.template("Plan").unwrap().0, true);
    let shared = assets
        .resolve_frame(&config, &plan, VisualPose::Idle { elapsed_frames: 0 })
        .unwrap();
    assert!(Arc::ptr_eq(&first.frame, &shared.frame));
    assert_eq!(shared.opacity, 0.5);
    assert_eq!((first.frame.offset_x, first.frame.offset_y), (-1, -2));
    assert_eq!(&first.frame.rgba()[0..4], &[40, 40, 40, 0]);
    assert_eq!(&first.frame.rgba()[4..8], &[255, 0, 0, 255]);
    assert_eq!(&first.frame.rgba()[12..16], &[40, 40, 40, 255]);
    e.identity = engine_render_proto::Identity::trusted(1);
    let second = assets
        .resolve_frame(&config, &e, VisualPose::Idle { elapsed_frames: 0 })
        .unwrap();
    assert_eq!(&second.frame.rgba()[4..8], &[0, 255, 0, 255]);
    assert_eq!(&second.frame.rgba()[12..16], &first.frame.rgba()[12..16]);
    assert!(first.frame.depth()[0].is_infinite() && first.frame.depth()[0].is_sign_negative());
    assert_eq!(first.frame.depth()[1], -1.0);
    assert_eq!(first.frame.depth()[2], -1.0);
    // A viewer remap must not follow the entity's owner or reuse another viewer's palette.
    let viewer = VisualConfig::compile(
        "v",
        &text.replace("Remap=House", "Remap=Viewer"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let mut scene = VisualAssets::load(&viewer, &source, AssetLimits::default()).unwrap();
    for (observer, want) in [(0, &first), (1, &second), (0, &first)] {
        scene.observer = Some(observer);
        let visual = scene
            .resolve_frame(&viewer, &e, VisualPose::Idle { elapsed_frames: 0 })
            .unwrap();
        assert_eq!(visual.frame.rgba(), want.frame.rgba());
    }
}

mod sharing;

#[test]
fn bounded_loading_rejects_oversized_source_but_not_oversized_cached_frame() {
    let compiled = rules();
    let config = VisualConfig::compile(
        "v",
        "[Visual:Tank]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\n",
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let source = Source(BTreeMap::from([
        ("tank.shp".into(), shp()),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    let limits = AssetLimits {
        max_decoded_pixels: 3,
        ..Default::default()
    };
    assert!(VisualAssets::load(&config, &source, limits).is_err());
    let limits = AssetLimits {
        max_cached_bytes: 31,
        ..Default::default()
    };
    let mut assets = VisualAssets::load(&config, &source, limits).unwrap();
    let tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let first = assets.resolve_frame(&config, &tank, pose).unwrap();
    let second = assets.resolve_frame(&config, &tank, pose).unwrap();
    assert_eq!(first.frame.rgba(), second.frame.rgba());
    assert!(!Arc::ptr_eq(&first.frame, &second.frame));
}

#[test]
fn shared_shadow_survives_house_frame_churn() {
    let compiled = rules();
    let colors = |value: &str| vec![value; 16].join(",");
    let text = format!(
        "[Visual:Tank]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\nRemap=House\nShadow=yes\n[House:0]\nColors={}\n[House:1]\nColors={}\n[House:2]\nColors={}\n",
        colors("ff0000"),
        colors("00ff00"),
        colors("0000ff")
    );
    let config = VisualConfig::compile("v", &text, &compiled.rules, &compiled.symbols).unwrap();
    let source = Source(BTreeMap::from([
        ("tank.shp".into(), two_frame_shp()),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    let limits = AssetLimits {
        max_cached_frames: 3,
        max_cached_bytes: 24,
        ..Default::default()
    };
    let mut assets = VisualAssets::load(&config, &source, limits).unwrap();
    let mut tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let first = assets.resolve_frame(&config, &tank, pose).unwrap();
    tank.identity = engine_render_proto::Identity::trusted(1);
    let second = assets.resolve_frame(&config, &tank, pose).unwrap();
    assert!(Arc::ptr_eq(
        first.shadow.as_ref().unwrap(),
        second.shadow.as_ref().unwrap()
    ));
    tank.identity = engine_render_proto::Identity::trusted(2);
    let third = assets.resolve_frame(&config, &tank, pose).unwrap();
    assert!(Arc::ptr_eq(
        first.shadow.as_ref().unwrap(),
        third.shadow.as_ref().unwrap()
    ));
    tank.identity = engine_render_proto::Identity::trusted(1);
    let hit = assets.resolve_frame(&config, &tank, pose).unwrap();
    assert!(Arc::ptr_eq(&second.frame, &hit.frame));
    tank.identity = engine_render_proto::Identity::trusted(0);
    let evicted = assets.resolve_frame(&config, &tank, pose).unwrap();
    assert!(!Arc::ptr_eq(&first.frame, &evicted.frame));
    assert!(Arc::ptr_eq(
        first.shadow.as_ref().unwrap(),
        evicted.shadow.as_ref().unwrap()
    ));
}

#[test]
fn attached_layers_validate_and_share_primary_frame_cache_and_alpha() {
    let compiled = rules();
    let base = "[Visual:Tank]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\nAnchor=2,3\n";
    let layer = "[Layer:Tank:Bib]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\nAnchor=2,3\nOrder=Behind\nBlueprint=Show\nFacing=Turret\nPickable=yes\n";
    let config = VisualConfig::compile(
        "v",
        &(base.to_owned() + layer),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let tank = entity(compiled.symbols.template("Tank").unwrap().0, true);
    let part = &config.layers(tank.template_id)[0];
    assert!(part.behind && part.turret_facing && part.show_blueprint && part.pickable);
    let source = Source(BTreeMap::from([
        ("tank.shp".into(), shp()),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let body = assets.resolve_frame(&config, &tank, pose).unwrap();
    let part = assets.resolve_layer(&config, &tank, 0, pose).unwrap();
    assert!(Arc::ptr_eq(&body.frame, &part.frame));
    assert_eq!(body.opacity, part.opacity);
    for bad in [
        layer.to_owned(),
        (base.to_owned() + layer).replace("Order=Behind", "Order=Wrong"),
        (base.to_owned() + layer).replace("Blueprint=Show", "Blueprint=yes"),
        (base.to_owned() + layer).replace("Pickable=yes", "Pickable=maybe"),
        (base.to_owned() + layer).replace("Facing=Turret", "Facing=Unknown"),
        base.to_owned() + layer + "Alpha=50%\n",
    ] {
        assert!(
            VisualConfig::compile("bad", &bad, &compiled.rules, &compiled.symbols).is_err(),
            "{bad}"
        );
    }
    let mut many_layers = base.to_owned();
    for index in 0..9 {
        many_layers.push_str(&format!(
            "[Layer:Tank:Part{index}]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\n"
        ));
    }
    let config =
        VisualConfig::compile("many", &many_layers, &compiled.rules, &compiled.symbols).unwrap();
    assert_eq!(config.layers(tank.template_id).len(), 9);
}

#[test]
fn layer_animation_and_optional_turret_facing_select_authored_frames() {
    let compiled = rules();
    let text = "[Visual:Tank]\nKind=SHP\nImage=frames.shp\nPalette=unit.pal\n[Layer:Tank:Anim]\nKind=SHP\nImage=frames.shp\nPalette=unit.pal\nIdle.Frames=2\nIdle.Ticks=2\n[Layer:Tank:Turret]\nKind=SHP\nImage=frames.shp\nPalette=unit.pal\nIdle.Facings=2\nIdle.Stride=1\nFacing=Turret\n";
    let config = VisualConfig::compile("v", text, &compiled.rules, &compiled.symbols).unwrap();
    let source = Source(BTreeMap::from([
        ("frames.shp".into(), two_frame_shp()),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let mut tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    tank.turret_facing = Some(32768);
    let at_zero = VisualPose::Idle { elapsed_frames: 0 };
    let body = assets.resolve_frame(&config, &tank, at_zero).unwrap();
    let anim0 = assets.resolve_layer(&config, &tank, 0, at_zero).unwrap();
    let anim1 = assets
        .resolve_layer(&config, &tank, 0, VisualPose::Idle { elapsed_frames: 2 })
        .unwrap();
    let turret = assets.resolve_layer(&config, &tank, 1, at_zero).unwrap();
    assert!(Arc::ptr_eq(&body.frame, &anim0.frame));
    assert!(Arc::ptr_eq(&anim1.frame, &turret.frame));
    assert!(!Arc::ptr_eq(&anim0.frame, &anim1.frame));
    tank.turret_facing = None;
    let fallback = assets.resolve_layer(&config, &tank, 1, at_zero).unwrap();
    assert!(Arc::ptr_eq(&fallback.frame, &body.frame));
}

#[test]
fn inherited_anchor_uses_each_canvas_without_moving_explicit_layers() {
    let compiled = rules();
    let text = "\
[Visual:Tank]
Kind=SHP
Image=body.shp
Palette=unit.pal
Anchor=0,15
CenterAnchor=yes
[Layer:Tank:Flag]
Kind=SHP
Image=flag.shp
Palette=unit.pal
[Layer:Tank:Icon]
Kind=SHP
Image=flag.shp
Palette=unit.pal
Anchor=3,5
";
    let cfg = VisualConfig::compile("v", text, &compiled.rules, &compiled.symbols).unwrap();
    let mut flag = shp();
    // Same painted pixels on a larger odd canvas, with a compensating frame origin.
    flag[2..6].copy_from_slice(&[19, 0, 17, 0]);
    flag[8..12].copy_from_slice(&[9, 0, 8, 0]);
    let source = Source(BTreeMap::from([
        ("body.shp".into(), shp()),
        ("flag.shp".into(), flag),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    let mut assets = VisualAssets::load(&cfg, &source, AssetLimits::default()).unwrap();
    let e = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let body = assets.resolve_frame(&cfg, &e, pose).unwrap().frame;
    assert_eq!((body.offset_x, body.offset_y), (0, -15));
    for (slot, layer) in cfg.layers(e.template_id).iter().enumerate() {
        let frame = assets.resolve_layer(&cfg, &e, slot, pose).unwrap().frame;
        let expected = if layer.name == "Flag" {
            (0, -15)
        } else {
            (6, 3)
        };
        assert_eq!((frame.offset_x, frame.offset_y), expected);
    }
}

#[test]
fn layers_resolve_relative_depth_and_anchor_again_when_recompiled() {
    let compiled = rules();
    let compile =
        |text: &str| VisualConfig::compile("layers.ini", text, &compiled.rules, &compiled.symbols);
    let base =
        "[Visual:Tank]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\nAnchor=5,8\nDepthBias=10\n";
    let layer = "[Layer:Tank:Part]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\n";
    let relative = base.to_owned() + layer + "DepthOffset=2\n";
    let explicit = base.to_owned() + layer + "Anchor=5,8\nDepthBias=12\n";
    assert_eq!(compile(&relative).unwrap(), compile(&explicit).unwrap());
    let changed = relative
        .replace("Anchor=5,8", "Anchor=13,21")
        .replace("DepthBias=10", "DepthBias=-10");
    let changed = compile(&changed).unwrap();
    let template = compiled.symbols.template("Tank").unwrap().0;
    let part = &changed.layers(template)[0];
    assert_eq!(part.visual.anchor, [13, 21]);
    assert_eq!(part.visual.depth_bias, -8);
    let overridden = compile(&(relative + "Anchor=1,2\n")).unwrap();
    assert_eq!(overridden.layers(template)[0].visual.anchor, [1, 2]);

    for bad in [
        base.to_owned() + layer + "DepthOffset=2\nDepthBias=11\n",
        base.to_owned() + "DepthOffset=2\n" + layer,
        base.to_owned() + layer + "DepthOffset=257\n",
        base.replace("DepthBias=10", "DepthBias=8192") + layer + "DepthOffset=2\n",
    ] {
        let error = compile(&bad).unwrap_err();
        assert!(error.message.contains("DepthOffset") || error.message.contains("depth bias"));
        assert!(error.line > 0, "{error}");
    }
}

#[test]
fn named_shp_sequence_switches_clips_and_checks_all_asset_ranges() {
    let compiled = rules();
    let compile = |text: &str| {
        VisualConfig::compile("sequence.ini", text, &compiled.rules, &compiled.symbols)
    };
    let text = "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nSequence=WalkAndFire\n\
[Sequence:WalkAndFire]\nMove.Frames=2\nMove.Ticks=2\nFire.Start=1\nFire.Ticks=3\nInfDeath.Frames=2\nInfDeath.Ticks=2\n";
    let config = compile(text).unwrap();
    let template = compiled.symbols.template("Tank").unwrap().0;
    let unit = entity(template, false);
    let visual = config.definition(template).unwrap();
    assert!(visual.has_move());
    assert_eq!(visual.death_duration(), Some(4));
    assert_eq!(
        visual.pose_with_motion(10, Some(9), Some(5)),
        VisualPose::Firing { elapsed_frames: 1 }
    );
    assert_eq!(
        visual.pose_with_motion(12, Some(9), Some(10)),
        VisualPose::Moving { elapsed_frames: 2 }
    );
    assert_eq!(
        visual.pose_with_motion(20, None, None),
        VisualPose::Idle { elapsed_frames: 20 }
    );

    let source = Source(BTreeMap::from([
        ("unit.shp".into(), two_frame_shp()),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let idle = assets
        .resolve_frame(&config, &unit, visual.pose(0, None))
        .unwrap();
    let walking = assets
        .resolve_frame(&config, &unit, VisualPose::Moving { elapsed_frames: 2 })
        .unwrap();
    let firing = assets
        .resolve_frame(&config, &unit, visual.pose(12, Some(11)))
        .unwrap();
    let death = assets
        .resolve_frame(&config, &unit, VisualPose::Death { elapsed_frames: 50 })
        .unwrap();
    assert!(!Arc::ptr_eq(&idle.frame, &walking.frame));
    assert!(Arc::ptr_eq(&firing.frame, &walking.frame));
    assert!(Arc::ptr_eq(&death.frame, &walking.frame));

    for prefix in ["Move", "InfDeath"] {
        let invalid =
            compile(&text.replace(&format!("{prefix}.Frames=2"), &format!("{prefix}.Frames=3")))
                .unwrap();
        assert!(VisualAssets::load(&invalid, &source, AssetLimits::default()).is_err());
    }
    for bad in [
        text.replace("Sequence=WalkAndFire", "Sequence=Missing"),
        text.replace("Sequence=WalkAndFire", "Sequence=WalkAndFire\nIdle.Start=0"),
        text.replace("Kind=SHP", "Kind=VXL\nHVA=unit.hva"),
    ] {
        assert!(compile(&bad).is_err(), "{bad}");
    }
}

#[test]
fn shp_load_checks_reachable_shapes_and_keeps_legitimate_blank_frames() {
    let compiled = rules();
    let text = "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nSequence=Rig\n\
[Sequence:Rig]\nMove.Facings=2\nMove.Stride=2\nInfDeath.Start=3\n";
    let compile = |text: &str| {
        VisualConfig::compile("sequence.ini", text, &compiled.rules, &compiled.symbols)
    };
    let source = Source(BTreeMap::from([
        (
            "unit.shp".into(),
            shp_frames(&[[1, 1], [2049, 1], [1, 1], [0, 2]]),
        ),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    // The bad frame lies in the stride gap. The shape table may contain it,
    // but no declared clip actually asks for it.
    let config = compile(text).unwrap();
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let unit = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let blank = assets
        .resolve_frame(&config, &unit, VisualPose::Death { elapsed_frames: 0 })
        .unwrap();
    assert!(blank.frame.valid());
    assert_eq!(blank.frame.rgba(), &[0; 4]);
    assert_eq!(blank.opacity, 0.0);
    let again = assets
        .resolve_frame(&config, &unit, VisualPose::Death { elapsed_frames: 0 })
        .unwrap();
    assert!(Arc::ptr_eq(&blank.frame, &again.frame));

    for changed in [
        text.replace("Move.Stride=2", "Move.Stride=2\nMove.Start=1"),
        text.replace("InfDeath.Start=3", "InfDeath.Start=1"),
    ] {
        let changed = compile(&changed).unwrap();
        let error = VisualAssets::load(&changed, &source, AssetLimits::default())
            .err()
            .unwrap();
        assert!(
            error.message.contains("frame 1") && error.message.contains("2049x1"),
            "{error}"
        );
    }

    let source = Source(BTreeMap::from([
        (
            "unit.shp".into(),
            shp_frames(&[[1, 1], [0, 0], [2, 1], [0, 2]]),
        ),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    let limits = AssetLimits {
        max_frame_pixels: 1,
        ..AssetLimits::default()
    };
    let error = VisualAssets::load(&config, &source, limits).err().unwrap();
    assert!(
        error.message.contains("frame 2 exceeds frame pixel budget"),
        "{error}"
    );
}

#[test]
fn skirmish_pack_infantry_he_uses_retail_die2_only() {
    let pack = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = engine_schema::RuleSources::read(&pack.join("rules.ini")).unwrap();
    let compiled = engine_schema::compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let text = crate::visuals::VisualConfig::read(pack.join("visuals.ini")).unwrap();
    let config =
        VisualConfig::compile("visuals.ini", &text, &compiled.rules, &compiled.symbols).unwrap();
    let warhead = |name| {
        compiled
            .symbols
            .iter()
            .find(|item| item.kind == engine_schema::RuleKind::Warhead && item.name == name)
            .unwrap()
            .id
    };
    for name in ["E1", "E1_FormDeployed", "E2", "ENGINEER"] {
        let visual = config
            .definition(compiled.symbols.template(name).unwrap().0)
            .unwrap();
        let he = visual.death_layout(Some(warhead("HE"))).unwrap();
        assert_eq!(
            (he.start, he.frames, he.ticks_per_frame),
            (149, 15, 1),
            "{name}"
        );
        for kind in ["AP", "FlakTWH", "Electric", "PrismWarhead"] {
            assert_eq!(
                visual.death_layout(Some(warhead(kind))),
                visual.death_layout(None),
                "{name} {kind}"
            );
        }
    }
}

#[test]
fn shp_palette_ramps_are_checked_and_local_to_the_cached_material() {
    let rules = rules();
    let colors = "PaletteRamp.10=021314\nPaletteRamp.15..17=FB3008,050202\nUnlit=yes";
    let compile = |params: &str| {
        let art = "Kind=SHP\nImage=tank.shp\nPalette=unit.pal";
        VisualConfig::compile(
            "palette",
            &format!("[Visual:Tank]\n{art}\n[Layer:Tank:Sign]\n{art}\n{params}\n"),
            &rules.rules,
            &rules.symbols,
        )
    };
    let config = compile(colors).unwrap();
    let source = Source(BTreeMap::from([
        ("tank.shp".into(), shp()),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let actor = entity(rules.symbols.template("Tank").unwrap().0, false);
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let sign = assets.resolve_layer(&config, &actor, 0, pose).unwrap();
    assert!(sign.frame.unlit);
    assert_eq!(sign.frame.rgba()[3], 0);
    assert_eq!(
        &sign.frame.rgba()[4..],
        &[128, 25, 5, 255, 40, 40, 40, 255, 2, 19, 20, 255]
    );
    let other = assets.resolve_frame(&config, &actor, pose).unwrap();
    assert!(!other.frame.unlit);
    assert_eq!(&other.frame.rgba()[4..8], &[40, 40, 40, 255]);
    for changed in [
        colors.replace("yes", "no"),
        colors.replace("FB3008", "FF0000"),
    ] {
        assert!(
            assets
                .resolve_layer(&compile(&changed).unwrap(), &actor, 0, pose)
                .is_err()
        );
    }
    for bad in [
        "PaletteRamp.0=000000",
        "PaletteRamp.256=000000",
        "PaletteRamp.3..2=AAAAAA,BBBBBB",
        "PaletteRamp.1..2=AAAAAA",
        "PaletteRamp.3=NOTRGB",
        "Unlit=1",
        "PaletteRamp.14..19=000000,FFFFFF\nPaletteRamp.19=AAAAAA",
        "Remap=House\nPaletteRamp.31=000000",
    ] {
        assert!(compile(bad).is_err(), "{bad}");
    }
}
