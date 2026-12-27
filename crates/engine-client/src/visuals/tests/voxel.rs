// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#[cfg(feature = "window")]
mod cache;

use super::{Source, entity, rules};
use crate::visuals::{AssetLimits, VisualAssets, VisualConfig, VisualPose};
use std::{collections::BTreeMap, sync::Arc};

#[test]
fn voxel_resolver_rounds_configured_headings_and_wraps_frame_and_shadow_cache() {
    let compiled = rules();
    let ini =
        "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nShadow=yes\n";
    let source = Source(BTreeMap::from([
        ("body.vxl".into(), voxel_bytes()),
        ("body.hva".into(), voxel_hva()),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    let mut tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    for (facings, inputs) in [
        (
            32_u16,
            vec![(0, 0), (1023, 0), (1024, 2048), (64512, 0), (65535, 0)],
        ),
        (
            8,
            vec![
                (0, 0),
                (4095, 0),
                (4096, 8192),
                (8191, 8192),
                (8192, 8192),
                (61439, 57344),
                (61440, 0),
                (65535, 0),
            ],
        ),
        (
            5,
            vec![
                (0, 0),
                (6553, 0),
                (6554, 13107),
                (58982, 52428),
                (58983, 0),
                (65535, 0),
            ],
        ),
    ] {
        let config = VisualConfig::compile(
            "v",
            &format!("{ini}Idle.Facings={facings}\n"),
            &compiled.rules,
            &compiled.symbols,
        )
        .unwrap();
        let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
        for (input, expected) in inputs {
            tank.facing = expected;
            let baseline = assets.resolve_frame(&config, &tank, pose).unwrap();
            tank.facing = input;
            let resolved = assets.resolve_frame(&config, &tank, pose).unwrap();
            assert!(
                Arc::ptr_eq(&baseline.frame, &resolved.frame),
                "{facings}: {input}"
            );
            assert!(
                Arc::ptr_eq(
                    baseline.shadow.as_ref().unwrap(),
                    resolved.shadow.as_ref().unwrap()
                ),
                "shadow {facings}: {input}"
            );
        }
        tank.facing = 0;
        let zero = assets.resolve_frame(&config, &tank, pose).unwrap();
        tank.facing = (65_536_u32 / u32::from(facings)) as u16;
        let next = assets.resolve_frame(&config, &tank, pose).unwrap();
        assert!(!Arc::ptr_eq(&zero.frame, &next.frame));
    }
}

#[test]
fn explicit_voxel_orientation_still_overrides_layout_heading() {
    use crate::visuals::VoxelOverrides;
    let compiled = rules();
    let ini = "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nIdle.Facings=1\nShadow=yes\n";
    let config = VisualConfig::compile("v", ini, &compiled.rules, &compiled.symbols).unwrap();
    let source = Source(BTreeMap::from([
        ("body.vxl".into(), voxel_bytes()),
        ("body.hva".into(), voxel_hva()),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let mut resolve = |yaw| {
        assets
            .resolve_frame_with_voxel(
                &config,
                &tank,
                pose,
                None,
                false,
                VoxelOverrides {
                    orientation: Some((yaw, 0, 0)),
                    ..Default::default()
                },
            )
            .unwrap()
    };
    let zero = resolve(0);
    let next = resolve(2048);
    assert!(!Arc::ptr_eq(&zero.frame, &next.frame));
    assert!(!Arc::ptr_eq(
        zero.shadow.as_ref().unwrap(),
        next.shadow.as_ref().unwrap()
    ));
    assert!(Arc::ptr_eq(&next.frame, &resolve(2048).frame));
}

#[test]
fn body_rock_override_does_not_affect_airborne_voxels() {
    use crate::visuals::VoxelOverrides;
    let compiled = rules();
    let ini = "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\n";
    let config = VisualConfig::compile("v", ini, &compiled.rules, &compiled.symbols).unwrap();
    let source = Source(BTreeMap::from([
        ("body.vxl".into(), voxel_bytes()),
        ("body.hva".into(), voxel_hva()),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let mut tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    tank.layer = engine_render_proto::Layer::Air;
    let idle = VisualPose::Idle { elapsed_frames: 0 };
    let plain = assets.resolve_frame(&config, &tank, idle).unwrap();
    let ignored = assets
        .resolve_frame_with_voxel(
            &config,
            &tank,
            idle,
            None,
            false,
            VoxelOverrides {
                body_rock: Some([1024, 512]),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(Arc::ptr_eq(&plain.frame, &ignored.frame));
}

#[test]
fn ground_gradient_tilts_body_and_attached_turret_and_their_shadows() {
    use crate::visuals::VoxelOverrides;
    let compiled = rules();
    let ini = "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nShadow=yes\n[Layer:Tank:Turret]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nFacing=Turret\nTurretOffset3D=4,0,0\nShadow=yes\n";
    let config = VisualConfig::compile("v", ini, &compiled.rules, &compiled.symbols).unwrap();
    let source = Source(BTreeMap::from([
        ("body.vxl".into(), voxel_bytes()),
        ("body.hva".into(), voxel_hva()),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let mut tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    tank.turret_facing = Some(16384);
    let idle = VisualPose::Idle { elapsed_frames: 0 };
    let slope = VoxelOverrides {
        ground_gradient: Some([3328, 0]),
        ..Default::default()
    };
    let flat = assets.resolve_frame(&config, &tank, idle).unwrap();
    let tilted = assets
        .resolve_frame_with_voxel(&config, &tank, idle, Some(1), false, slope)
        .unwrap();
    assert_ne!(flat.frame, tilted.frame);
    assert_ne!(flat.shadow.unwrap(), tilted.shadow.unwrap());
    let turret_flat = assets.resolve_layer(&config, &tank, 0, idle).unwrap();
    let turret_tilt = assets
        .resolve_layer_with_voxel(&config, &tank, 0, idle, Some(1), slope)
        .unwrap();
    assert_ne!(turret_flat.frame, turret_tilt.frame);
    assert_ne!(
        turret_flat.shadow.as_ref().unwrap(),
        turret_tilt.shadow.as_ref().unwrap()
    );
    let centered = VisualConfig::compile(
        "v",
        &ini.replace("TurretOffset3D=4,0,0", "TurretOffset3D=0,0,0"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let centered_shadow = assets
        .resolve_layer_with_voxel(&centered, &tank, 0, idle, Some(1), slope)
        .unwrap()
        .shadow
        .unwrap();
    let shifted_shadow = turret_tilt.shadow.unwrap();
    assert_ne!(
        (centered_shadow.offset_x, centered_shadow.offset_y),
        (shifted_shadow.offset_x, shifted_shadow.offset_y)
    );
}

#[test]
fn voxel_lighting_ini_requires_vxl_vpl_and_known_mode() {
    let compiled = rules();
    let base = "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\n";
    for setting in [
        "VoxelLighting=Diffuse",
        "VoxelLighting=BlinnPhong",
        "VoxelLighting=Unknown",
    ] {
        assert!(
            VisualConfig::compile(
                "v",
                &format!("{base}{setting}\n"),
                &compiled.rules,
                &compiled.symbols
            )
            .is_err()
        );
    }
    for mode in ["Flat", "Diffuse", "BlinnPhong"] {
        assert!(
            VisualConfig::compile(
                "v",
                &format!("{base}VPL=voxels.vpl\nVoxelLighting={mode}\n"),
                &compiled.rules,
                &compiled.symbols
            )
            .is_ok()
        );
    }
    assert!(
        VisualConfig::compile(
            "v",
            "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nVoxelLighting=Flat\n",
            &compiled.rules,
            &compiled.symbols
        )
        .is_err()
    );
}

#[test]
fn voxel_pose_ini_checks_kind_ranges_and_layer_scope() {
    let compiled = rules();
    let base = "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\n";
    for settings in [
        "VoxelScale=0",
        "VoxelScale=401",
        "BarrelPitch=16385",
        "TurretOffset3D=1,2",
        "ScalePivot=513,0,0",
        "VoxelSlerp=maybe",
    ] {
        assert!(
            VisualConfig::compile(
                "v",
                &format!("{base}{settings}\n"),
                &compiled.rules,
                &compiled.symbols
            )
            .is_err(),
            "{settings}"
        );
    }
    assert!(VisualConfig::compile("v", &format!("{base}[Layer:Tank:Turret]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nFirersPalette=yes\n"), &compiled.rules, &compiled.symbols).is_err());
    assert!(
        VisualConfig::compile(
            "v",
            "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nVoxelSlerp=yes\n",
            &compiled.rules,
            &compiled.symbols
        )
        .is_err()
    );
    assert!(
        VisualConfig::compile(
            "v",
            &format!("{base}VoxelScale=400\nBarrelPitch=-16384\nTurretOffset3D=-512,0,512\n"),
            &compiled.rules,
            &compiled.symbols
        )
        .is_ok()
    );
}

#[test]
fn firer_palette_cache_uses_resolved_palette_and_remap_and_falls_back() {
    use crate::visuals::VoxelOverrides;
    let compiled =
        engine_schema::compile_ini("rules", "[Entity:FirerA]\n[Entity:FirerB]\n[Entity:Shot]\n")
            .unwrap();
    let text = format!(
        "[Visual:FirerA]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=source.pal\n[Visual:FirerB]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=source.pal\nAnchor=1,0\n[Visual:Shot]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=shot.pal\nRemap=House\nFirersPalette=yes\n[House:0]\nColors={}\n[House:1]\nColors={}\n",
        vec!["FF0000"; 16].join(","),
        vec!["00FF00"; 16].join(",")
    );
    let config = VisualConfig::compile("v", &text, &compiled.rules, &compiled.symbols).unwrap();
    let mut voxels = voxel_bytes();
    let offset = voxels
        .windows(7)
        .position(|w| w == [0, 2, 10, 0, 0, 0, 2])
        .unwrap();
    voxels[offset + 2] = 16;
    let mut source_palette = vec![0; 768];
    let mut shot_palette = vec![0; 768];
    source_palette[50 * 3] = 63;
    shot_palette[50 * 3 + 2] = 63;
    let source = Source(BTreeMap::from([
        ("body.vxl".into(), voxels),
        ("body.hva".into(), voxel_hva()),
        ("source.pal".into(), source_palette),
        ("shot.pal".into(), shot_palette),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let shot = entity(compiled.symbols.template("Shot").unwrap().0, false);
    let a = compiled.symbols.template("FirerA").unwrap().0;
    let b = compiled.symbols.template("FirerB").unwrap().0;
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let mut resolve = |firer| {
        assets
            .resolve_frame_with_voxel(
                &config,
                &shot,
                pose,
                None,
                false,
                VoxelOverrides {
                    firer,
                    ..Default::default()
                },
            )
            .unwrap()
            .frame
    };
    let fallback = resolve(None);
    assert!(Arc::ptr_eq(&fallback, &resolve(Some((u32::MAX, 1)))));
    let first = resolve(Some((a, 0)));
    let second = resolve(Some((b, 0)));
    assert!(
        Arc::ptr_eq(&first, &second),
        "equivalent firer materials share the effective palette and remap cache key"
    );
    assert_ne!(first.rgba(), fallback.rgba());
    let other_house = resolve(Some((a, 1)));
    assert!(!Arc::ptr_eq(&first, &other_house));
    assert_ne!(first.rgba(), other_house.rgba());
    let plain = VisualConfig::compile(
        "v",
        &text.replace("FirersPalette=yes", "FirersPalette=no"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let baseline = assets.resolve_frame(&plain, &shot, pose).unwrap().frame;
    assert!(
        Arc::ptr_eq(&fallback, &baseline),
        "missing source keeps the projectile palette and House remap"
    );
}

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
    use crate::visuals::VoxelOverrides;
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
    let shifted_config = VisualConfig::compile(
        "v",
        &(ini.to_owned() + "ShadowOffset=3,0\n"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let shifted = assets
        .resolve_frame(&shifted_config, &tank, pose)
        .unwrap()
        .shadow
        .unwrap();
    assert_eq!(
        (shifted.offset_x, shifted.offset_y),
        (shadow.offset_x + 3, shadow.offset_y)
    );
    assert_eq!(shifted.rgba(), shadow.rgba());
    assert!(!Arc::ptr_eq(&shifted, &shadow));
    let shifted_again = assets
        .resolve_frame(&shifted_config, &tank, pose)
        .unwrap()
        .shadow
        .unwrap();
    assert!(Arc::ptr_eq(&shifted, &shifted_again));
    let invalid_offset = VisualConfig::compile(
        "v",
        &(ini.to_owned() + "ShadowOffset=257,0\n"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap_err();
    assert!(
        invalid_offset
            .to_string()
            .contains("ShadowOffset requires a VXL")
    );
    let shp = "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nShadowOffset=3,0\n";
    assert!(VisualConfig::compile("v", shp, &compiled.rules, &compiled.symbols).is_err());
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
    let scaling = VisualConfig::compile(
        "v",
        &(ini.to_owned() + "ShadowByHeight=0.5,0.1,512\n"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    tank.z = 2_i64 << 32;
    let air = assets
        .resolve_frame(&scaling, &tank, pose)
        .unwrap()
        .shadow
        .unwrap();
    assert!(air.width < shadow.width && air.height < shadow.height);
    for (altitude, expected) in [(0, &shadow), (512, &air)] {
        let result = assets
            .resolve_frame_with_voxel(
                &scaling,
                &tank,
                pose,
                None,
                false,
                VoxelOverrides {
                    height_above_ground: Some(altitude),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(Arc::ptr_eq(&result.shadow.unwrap(), expected));
    }
    let mut floor = |z| {
        assets
            .resolve_frame_with_voxel(
                &scaling,
                &tank,
                pose,
                None,
                false,
                VoxelOverrides {
                    height_above_ground: Some(z),
                    ..Default::default()
                },
            )
            .unwrap()
            .shadow
            .unwrap()
    };
    let minimum = floor(512 * 5);
    assert!(Arc::ptr_eq(&minimum, &floor(512 * 8)));
    assert!(!Arc::ptr_eq(&minimum, &air));
    for invalid in [
        "0.7,0.1",
        "0,0.1,256",
        "1.2,0.1,256",
        "0.7,0.8,256",
        "NaN,0.1,256",
        "0.7,0,1",
        "0.7,0.1,0",
        "0.7,0.1,256,1",
    ] {
        assert!(
            VisualConfig::compile(
                "v",
                &format!("{ini}ShadowByHeight={invalid}"),
                &compiled.rules,
                &compiled.symbols
            )
            .is_err(),
            "{invalid}"
        );
    }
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
    assert_ne!(a.frame.rgba(), b.frame.rgba());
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

#[test]
fn animated_hva_shadow_tracks_the_sampled_frame_and_wraps() {
    let compiled = rules();
    let ini = "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nShadow=yes\nIdle.Frames=2\nIdle.Ticks=1\n";
    let config = VisualConfig::compile("v", ini, &compiled.rules, &compiled.symbols).unwrap();
    let mut hva = voxel_hva();
    hva[16..20].copy_from_slice(&2_u32.to_le_bytes());
    let start = hva.len();
    hva.extend_from_within(start - 48..);
    hva[start + 12..start + 16].copy_from_slice(&16_f32.to_le_bytes());
    let source = Source(BTreeMap::from([
        ("body.vxl".into(), voxel_bytes()),
        ("body.hva".into(), hva),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let mut model = entity(compiled.symbols.template("Tank").unwrap().0, false);
    for layer in [
        engine_render_proto::Layer::Ground,
        engine_render_proto::Layer::Air,
    ] {
        model.layer = layer;
        let mut sample = |elapsed_frames| {
            assets
                .resolve_frame(&config, &model, VisualPose::Idle { elapsed_frames })
                .unwrap()
        };
        let initial = sample(0);
        let moved = sample(1);
        let repeated = sample(2);
        assert_ne!(initial.frame.offset_x, moved.frame.offset_x);
        let shadow = initial.shadow.unwrap();
        assert_ne!(shadow.offset_x, moved.shadow.unwrap().offset_x);
        assert!(Arc::ptr_eq(&shadow, &repeated.shadow.unwrap()));
    }
}
