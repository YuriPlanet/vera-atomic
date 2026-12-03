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

mod building_depth;
mod resource;

struct Source(BTreeMap<String, Vec<u8>>);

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

fn two_frame_shp() -> Vec<u8> {
    shp_frames(&[[1, 1]; 2])
}

fn shp_frames(sizes: &[[u16; 2]]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [0_u16, 1, 1, sizes.len() as u16] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let mut offset = 8 + sizes.len() as u32 * 24;
    let mut pixels = Vec::new();
    for (index, &[width, height]) in sizes.iter().enumerate() {
        for value in [0_u16, 0, width, height] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        let count = u32::from(width) * u32::from(height);
        bytes.extend_from_slice(&[0; 12]);
        bytes.extend_from_slice(&(if count == 0 { 0 } else { offset }).to_le_bytes());
        pixels.extend(std::iter::repeat_n(index as u8 + 1, count as usize));
        offset += count;
    }
    bytes.extend_from_slice(&pixels);
    bytes
}

fn voxel_bytes() -> Vec<u8> {
    let mut bytes = b"Voxel Animation\0".to_vec();
    for value in [0_u32, 1, 1, 28] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let mut name = [0_u8; 16];
    name[..4].copy_from_slice(b"body");
    bytes.extend_from_slice(&name);
    bytes.extend_from_slice(&[0; 12]);
    for value in [0_i32, 7, 0, 0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[0, 2, 10, 0, 0, 0, 2, 1, 1, 50, 0, 1]);
    for value in [0_u32, 8, 16] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&1.0_f32.to_le_bytes());
    for value in [
        1.0_f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
    ] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    for value in [-4.0_f32, -4.0, 0.0, 4.0, 4.0, 8.0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[2, 1, 2, 4]);
    bytes
}

fn voxel_hva() -> Vec<u8> {
    let mut bytes = vec![0_u8; 16];
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    let mut name = [0_u8; 16];
    name[..4].copy_from_slice(b"body");
    bytes.extend_from_slice(&name);
    for value in [
        1.0_f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
    ] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn vpl_bytes(mapped: u8) -> Vec<u8> {
    let mut bytes = vec![0; 16 + 768 + 256];
    bytes[8..12].copy_from_slice(&1_u32.to_le_bytes());
    bytes[(16 + 768 + 1)..].fill(mapped);
    bytes
}

fn rules() -> engine_schema::Compilation {
    compile_ini("rules.ini", "[Entity:Tank]\nAppearance.Alpha=75%\nWeapons.Slots=Gun\n[WeaponSlot:Gun]\n[Entity:Plan]\nBlueprint=yes\nFootprint=Offset(0,0)\n").unwrap()
}

#[test]
fn body_turn_defaults_to_voxel_only_and_shp_can_opt_in() {
    let c = rules();
    let source = "[Visual:Tank]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\nBodyTurnPerTick=2048\n[Visual:Plan]\nKind=VXL\nImage=plan.vxl\nHVA=plan.hva\nPalette=unit.pal\n";
    let config = VisualConfig::compile("visual.ini", source, &c.rules, &c.symbols).unwrap();
    assert_eq!(
        config
            .definition(c.symbols.template("Tank").unwrap().0)
            .unwrap()
            .body_turn_per_tick,
        2048
    );
    assert_eq!(
        config
            .definition(c.symbols.template("Plan").unwrap().0)
            .unwrap()
            .body_turn_per_tick,
        4096
    );
    let default_shp = source.replace("BodyTurnPerTick=2048\n", "");
    let config = VisualConfig::compile("visual.ini", &default_shp, &c.rules, &c.symbols).unwrap();
    assert_eq!(
        config
            .definition(c.symbols.template("Tank").unwrap().0)
            .unwrap()
            .body_turn_per_tick,
        0
    );
    for invalid in ["32769", "-1", "bad"] {
        let source = source.replace(
            "BodyTurnPerTick=2048",
            &format!("BodyTurnPerTick={invalid}"),
        );
        assert!(VisualConfig::compile("visual.ini", &source, &c.rules, &c.symbols).is_err());
    }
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
        config.muzzle_facing(&cue(0), Some(16384)),
        config.muzzle(&cue(16384))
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
        "[Visual:Tank]\nKind=VXL\nImage=x\nHVA=x\nPalette=y\nDepthMode=Ground\n",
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
    assert_eq!(ground.frame.depth[1], 0.5);
    assert_eq!(ground.frame.depth[2], 1.5);
    assert!(ground.frame.depth[0].is_infinite() && ground.frame.depth[0].is_sign_negative());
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
    let mut too_many = base.to_owned();
    for index in 0..9 {
        too_many.push_str(&format!(
            "[Layer:Tank:Part{index}]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\n"
        ));
    }
    assert!(VisualConfig::compile("bad", &too_many, &compiled.rules, &compiled.symbols).is_err());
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
fn configured_transients_select_only_their_declared_template_and_cue() {
    let compiled = rules();
    let text = "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\n\
Particle.Trigger=DamageApplied\nParticle.Count=7\nParticle.Ticks=9\nParticle.Speed=18\nParticle.Color=ffba70\n\
Smudge.Trigger=EntityDestroyed\nSmudge.Radius=80\nSmudge.Ticks=90\n\
[Layer:Tank:Barrel]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nRecoil.Distance=20\nRecoil.Ticks=6\n";
    let compile =
        |text: &str| VisualConfig::compile("effects.ini", text, &compiled.rules, &compiled.symbols);
    let config = compile(text).unwrap();
    let template = compiled.symbols.template("Tank").unwrap().0;
    let entity = Handle(99);
    let impact = CueKind::DamageApplied {
        template,
        entity,
        pose: None,
    };
    let death = CueKind::EntityDestroyed {
        template,
        entity,
        pose: None,
        warhead: None,
    };
    let unrelated = CueKind::DamageApplied {
        template: u32::MAX,
        entity,
        pose: None,
    };
    assert_eq!(
        config.particles(&impact),
        Some(ParticleStyle {
            count: 7,
            ticks: 9,
            speed_leptons: 18,
            color: [255, 186, 112],
        })
    );
    assert_eq!(config.smudge(&death).unwrap().radius_leptons, 80);
    assert_eq!(config.smudge(&impact), None);
    assert_eq!(config.particles(&death), None);
    assert_eq!(config.particles(&unrelated), None);
    assert_eq!(
        config.layers(template)[0].recoil,
        Some(Recoil {
            distance_leptons: 20,
            ticks: 6
        })
    );
    for (old, replacement) in [
        ("Particle.Count=7", "Particle.Count=17"),
        ("Particle.Color=ffba70", "Particle.Color=red"),
        ("Particle.Trigger=DamageApplied", "Particle.Trigger=OnFire"),
        ("Smudge.Radius=80", "Smudge.Radius=0"),
        ("Smudge.Radius=80", "Smudge.Radius=126"),
        ("Recoil.Ticks=6", "Recoil.Ticks=0"),
    ] {
        let bad = text.replace(old, replacement);
        let error = compile(&bad).unwrap_err();
        assert_eq!(
            bad.lines().nth(error.line - 1),
            Some(replacement),
            "{error}"
        );
    }
}

#[test]
fn voxel_vpl_is_explicit_bounded_shared_and_part_of_frame_cache_key() {
    let compiled = rules();
    let body =
        "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nVPL=A.VPL\n";
    let part = "[Layer:Tank:Turret]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nVPL=a.vpl\n";
    let other = "[Visual:Plan]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nVPL=b.vpl\n[Layer:Tank:Unlit]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\n";
    let config = VisualConfig::compile(
        "v",
        &(body.to_owned() + part + other),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let mut palette = vec![0; 768];
    palette[3] = 63;
    palette[7] = 63;
    let source = Source(BTreeMap::from([
        ("body.vxl".into(), voxel_bytes()),
        ("body.hva".into(), voxel_hva()),
        ("unit.pal".into(), palette),
        ("a.vpl".into(), vpl_bytes(1)),
        ("b.vpl".into(), vpl_bytes(2)),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let plan = entity(compiled.symbols.template("Plan").unwrap().0, false);
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let a = assets.resolve_frame(&config, &tank, pose).unwrap();
    let same = assets.resolve_layer(&config, &tank, 0, pose).unwrap();
    let b = assets.resolve_frame(&config, &plan, pose).unwrap();
    let unlit = assets.resolve_layer(&config, &tank, 1, pose).unwrap();
    assert!(Arc::ptr_eq(&a.frame, &same.frame));
    assert!(!Arc::ptr_eq(&a.frame, &b.frame));
    assert!(!Arc::ptr_eq(&a.frame, &unlit.frame));
    assert_ne!(a.frame.rgba, b.frame.rgba);
    let swapped = VisualConfig::compile(
        "v",
        &(body.replace("A.VPL", "b.vpl") + part + other),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    assert!(assets.resolve_frame(&swapped, &tank, pose).is_err());
    let swapped_layer = VisualConfig::compile(
        "v",
        &(body.to_owned() + &part.replace("a.vpl", "b.vpl") + other),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    assert!(
        assets
            .resolve_layer(&swapped_layer, &tank, 0, pose)
            .is_err()
    );
    let changed_hva = VisualConfig::compile(
        "v",
        &(body.replace("body.hva", "other.hva") + part + other),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    assert!(assets.resolve_frame(&changed_hva, &tank, pose).is_err());
    let limits = AssetLimits {
        max_decoded_pixels: 255,
        ..Default::default()
    };
    assert!(VisualAssets::load(&config, &source, limits).is_err());
    let limits = AssetLimits {
        max_source_bytes: 768 + 1039,
        ..Default::default()
    };
    assert!(VisualAssets::load(&config, &source, limits).is_err());
    assert!(
        VisualConfig::compile(
            "v",
            "[Visual:Tank]\nKind=SHP\nImage=x\nPalette=y\nVPL=a.vpl\n",
            &compiled.rules,
            &compiled.symbols
        )
        .is_err()
    );
}
