// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Source, entity, rules};
use crate::visuals::{AssetLimits, VisualAssets, VisualConfig, VisualPose};
use std::{collections::BTreeMap, sync::Arc};

pub(super) fn voxel_bytes() -> Vec<u8> {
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

pub(super) fn voxel_hva() -> Vec<u8> {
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

#[test]
fn ini_voxel_shadow_is_bounded_cached_and_can_be_disabled() {
    let compiled = rules();
    let ini = "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nShadow=yes\nShadowIndex=0\n";
    let config = VisualConfig::compile("v", ini, &compiled.rules, &compiled.symbols).unwrap();
    let source = Source(BTreeMap::from([
        ("body.vxl".into(), voxel_bytes()),
        ("body.hva".into(), voxel_hva()),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let mut tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let shadow = assets
        .resolve_frame(&config, &tank, pose)
        .unwrap()
        .shadow
        .unwrap();
    let again = assets
        .resolve_frame(&config, &tank, pose)
        .unwrap()
        .shadow
        .unwrap();
    assert!(Arc::ptr_eq(&shadow, &again));
    assert!(shadow.rgba().as_chunks::<4>().0.iter().any(|p| p[3] == 255));
    let slope = assets
        .resolve_frame_on_ramp(&config, &tank, pose, Some(1))
        .unwrap()
        .shadow
        .unwrap();
    let slope_again = assets
        .resolve_frame_on_ramp(&config, &tank, pose, Some(1))
        .unwrap()
        .shadow
        .unwrap();
    assert!(!Arc::ptr_eq(&shadow, &slope));
    assert!(Arc::ptr_eq(&slope, &slope_again));
    assert_ne!(shadow.rgba(), slope.rgba());
    tank.layer = engine_render_proto::Layer::Air;
    let air = assets
        .resolve_frame(&config, &tank, pose)
        .unwrap()
        .shadow
        .unwrap();
    assert!(air.width < shadow.width && air.height < shadow.height);
    let disabled = VisualConfig::compile(
        "v",
        &(ini.to_owned() + "NoShadow=yes\n"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    assert!(
        assets
            .resolve_frame(&disabled, &tank, pose)
            .unwrap()
            .shadow
            .is_none()
    );
    let invalid = VisualConfig::compile(
        "v",
        &ini.replace("ShadowIndex=0", "ShadowIndex=1"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    assert!(VisualAssets::load(&invalid, &source, AssetLimits::default()).is_err());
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
