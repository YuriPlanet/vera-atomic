// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_assets::{ArchiveSource, AssetError, SharedBytes};
use engine_render_proto::{
    Entity, Handle, Layer,
    fx::{CueKind, Point, Pose},
};
use engine_schema::compile_ini;
use std::{collections::BTreeMap, sync::Arc};

struct Source(BTreeMap<String, Vec<u8>>);
impl ArchiveSource for Source {
    fn read(&self, name: &str, max: usize) -> Result<Option<SharedBytes>, AssetError> {
        match self.0.get(&name.to_ascii_lowercase()) {
            Some(bytes) if bytes.len() > max => Err(AssetError::ParseError {
                format: "fixture".into(),
                detail: "too large".into(),
            }),
            Some(bytes) => Ok(Some(Arc::<[u8]>::from(bytes.clone()).into())),
            None => Ok(None),
        }
    }
}

fn shp() -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [0_u16, 2, 2, 1, 1, 1, 2, 2] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[0; 12]);
    bytes.extend_from_slice(&32_u32.to_le_bytes());
    bytes.extend_from_slice(&[0, 16, 31, 10]);
    bytes
}

fn rules() -> engine_schema::Compilation {
    compile_ini("rules.ini", "[Entity:Tank]\nAppearance.Alpha=75%\nWeapons.Slots=Gun\n[WeaponSlot:Gun]\n[Entity:Plan]\nBlueprint=yes\nFootprint=Offset(0,0)\n").unwrap()
}
fn entity(template_id: u32, pending: bool) -> Entity {
    Entity {
        handle: Handle(1),
        x: 0,
        y: 0,
        z: 0,
        layer: Layer::Ground,
        surface_id: 0,
        facing: 0,
        house: 0,
        template_id,
        blueprint_pending: pending,
        health: None,
        turret_facing: None,
        teleport_seq: None,
    }
}

#[test]
fn binds_names_without_changing_rules_and_preserves_alpha_priority() {
    let c = rules();
    let hash = c.rules.fingerprint();
    let ini = "[Visual:Tank]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\nAnchor=20,30\nAlpha=25%\nIdle.Facings=8\nIdle.Stride=2\nIdle.Frames=2\nFire.Start=16\nFireFLH.Gun=256,-128,64\n[Visual:Plan]\nKind=VXL\nImage=plan.vxl\nHVA=plan.hva\nPalette=unit.pal\n";
    let config = VisualConfig::compile("visual.ini", ini, &c.rules, &c.symbols).unwrap();
    let tank = c.symbols.template("Tank").unwrap().0;
    let plan = c.symbols.template("Plan").unwrap().0;
    assert_eq!(config.alpha(&entity(tank, false)), 0.25);
    assert_eq!(config.alpha(&entity(plan, true)), 0.5);
    assert_eq!(config.alpha(&entity(plan, false)), 1.0);
    assert_eq!(
        config.definition(tank).unwrap().idle.frame(16384, 1),
        Some(5)
    );
    assert_eq!(config.definition(tank).unwrap().fire.unwrap().start, 16);
    assert_eq!(c.rules.fingerprint(), hash);
    let no_override = VisualConfig::compile(
        "v",
        "[Visual:Tank]\nKind=SHP\nImage=x.shp\nPalette=x.pal\n",
        &c.rules,
        &c.symbols,
    )
    .unwrap();
    assert_eq!(no_override.alpha(&entity(tank, false)), 0.75);
}

#[test]
fn shot_flh_uses_committed_pose_facing_and_logical_slot() {
    let c = rules();
    let config = VisualConfig::compile(
        "v",
        "[Visual:Tank]\nKind=SHP\nImage=x.shp\nPalette=x.pal\nFireFLH.Gun=256,-128,64\nFireBeam.Gun=yes\n",
        &c.rules,
        &c.symbols,
    )
    .unwrap();
    let template = c.symbols.template("Tank").unwrap().0;
    let weapon_slot = c.rules.templates()[template as usize].weapon_slots[0].0;
    let cue = |facing| CueKind::WeaponFired {
        source: Handle(4),
        source_template: template,
        weapon_slot,
        weapon_index: 0,
        ability: 0,
        source_pose: Pose {
            position: Point {
                x: 3_i64 << 32,
                y: 4_i64 << 32,
                z: 5_i64 << 32,
            },
            layer: Layer::Ground,
            surface_id: 0,
        },
        facing,
        target: None,
        aim: Pose {
            position: Point { x: 0, y: 0, z: 0 },
            layer: Layer::Ground,
            surface_id: 0,
        },
    };
    assert!(config.is_beam(&cue(0)));
    assert_eq!(
        config.muzzle(&cue(0)),
        Some(Point {
            x: 4_i64 << 32,
            y: (4_i64 << 32) + (1_i64 << 31),
            z: (5_i64 << 32) + (1_i64 << 30)
        })
    );
    assert_eq!(
        config.muzzle(&cue(16384)),
        Some(Point {
            x: (3_i64 << 32) - (1_i64 << 31),
            y: 5_i64 << 32,
            z: (5_i64 << 32) + (1_i64 << 30)
        })
    );
    assert_eq!(
        config.muzzle(&cue(32768)),
        Some(Point {
            x: 2_i64 << 32,
            y: (4_i64 << 32) - (1_i64 << 31),
            z: (5_i64 << 32) + (1_i64 << 30)
        })
    );
    assert_eq!(
        config.muzzle(&cue(49152)),
        Some(Point {
            x: (3_i64 << 32) + (1_i64 << 31),
            y: 3_i64 << 32,
            z: (5_i64 << 32) + (1_i64 << 30)
        })
    );
}

#[test]
fn malformed_definitions_are_not_silently_accepted() {
    let c = rules();
    for text in [
        "[Visual:Missing]\nKind=SHP\nImage=x\nPalette=y\n",
        "[Visual:Tank]\nKind=SHP\nImage=x\nPalette=y\nAlpha=NaN\n",
        "[Visual:Tank]\nKind=SHP\nImage=x\nPalette=y\nIdle.Facings=0\n",
        "[Visual:Tank]\nKind=SHP\nImage=x\nPalette=y\nDepthMode=Unknown\n",
        "[Visual:Tank]\nKind=SHP\nImage=x\nPalette=y\nDepthBias=8193\n",
        "[Visual:Tank]\nKind=SHP\nImage=x\nPalette=y\nDepthBias=nan\n",
        "[Visual:Tank]\nKind=VXL\nImage=x\nHVA=x\nPalette=y\nDepthMode=Flat\n",
        "[Visual:Tank]\nKind=SHP\nImage=x\nPalette=y\nFireFLH.Nope=1,2,3\n",
        "[House:32]\nColors=000000\n",
        "[Visual:Tank]\nKind=SHP\nKind=VXL\nImage=x\nPalette=y\n",
    ] {
        assert!(
            VisualConfig::compile("v", text, &c.rules, &c.symbols).is_err(),
            "{text}"
        );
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
    assert_eq!(vertical.frame.depth[1], 1.5);
    assert_eq!(vertical.frame.depth[2], 0.5);
    assert_eq!(flat.frame.depth[1], 30.0);
    assert_eq!(flat.frame.depth[2], 30.0);
    assert!(flat.frame.depth[0].is_infinite() && flat.frame.depth[0].is_sign_negative());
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
            .depth[1],
        -3.0
    );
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
    assert_eq!(&first.frame.rgba[0..4], &[40, 40, 40, 0]);
    assert_eq!(&first.frame.rgba[4..8], &[255, 0, 0, 255]);
    assert_eq!(&first.frame.rgba[12..16], &[40, 40, 40, 255]);
    e.house = 1;
    let second = assets
        .resolve_frame(&config, &e, VisualPose::Idle { elapsed_frames: 0 })
        .unwrap();
    assert_eq!(&second.frame.rgba[4..8], &[0, 255, 0, 255]);
    assert_eq!(&second.frame.rgba[12..16], &first.frame.rgba[12..16]);
    assert!(first.frame.depth[0].is_infinite() && first.frame.depth[0].is_sign_negative());
    assert_eq!(first.frame.depth[1], 1.5);
    assert_eq!(first.frame.depth[2], 0.5);
}

#[test]
fn bounded_loading_and_frame_cache_fail_explicitly() {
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
    assert!(
        assets
            .resolve_frame(
                &config,
                &entity(compiled.symbols.template("Tank").unwrap().0, false),
                VisualPose::Idle { elapsed_frames: 0 }
            )
            .is_err()
    );
}
