// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn discovered_parts_are_optional_but_present_parts_require_hva() {
    let compiled = compile_ini("rules.ini", "[Entity:Tank]\n[Tag:Alternate]\n").unwrap();
    let ini = "[Visual:Tank]\nKind=VXL\nImage=tank.vxl\nPalette=unit.pal\nVoxelParts=yes\nAlternate.Tag=Alternate\nIdle.Frames=2\nShadow=yes\nShadowIndex=1\n";
    let config = VisualConfig::compile("v", ini, &compiled.rules, &compiled.symbols).unwrap();
    let no_discovery = ini
        .replace("VoxelParts=yes\n", "")
        .replace("Alternate.Tag=Alternate\n", "");
    assert!(
        VisualConfig::compile("v", &no_discovery, &compiled.rules, &compiled.symbols).is_err(),
        "literal VXL still requires HVA"
    );
    let explicit = format!(
        "{ini}[Layer:Tank:AuthoredTurret]\nKind=VXL\nImage=tanktur.vxl\nHVA=tanktur.hva\nPalette=unit.pal\nFacing=Turret\n"
    );
    let explicit =
        VisualConfig::compile("v", &explicit, &compiled.rules, &compiled.symbols).unwrap();
    let template = compiled.symbols.template("Tank").unwrap().0;
    assert_eq!(
        explicit.layers(template).len(),
        2,
        "explicit turret suppresses the generated duplicate"
    );
    let base = voxel_bytes();
    let mut body = base[..32].to_vec();
    body[20..24].copy_from_slice(&2_u32.to_le_bytes());
    body[24..28].copy_from_slice(&2_u32.to_le_bytes());
    body.extend_from_slice(&base[32..60]);
    let mut extra = base[32..60].to_vec();
    extra[..16].fill(0);
    extra[..5].copy_from_slice(b"extra");
    body.extend_from_slice(&extra);
    body.extend_from_slice(&base[60..88]);
    body.extend_from_slice(&base[88..180]);
    body.extend_from_slice(&base[88..180]);
    let one_hva = voxel_hva();
    let mut animated_hva = one_hva[..24].to_vec();
    animated_hva[16..20].copy_from_slice(&2_u32.to_le_bytes());
    animated_hva[20..24].copy_from_slice(&2_u32.to_le_bytes());
    animated_hva.extend_from_slice(&one_hva[24..40]);
    let mut extra_name = [0; 16];
    extra_name[..5].copy_from_slice(b"extra");
    animated_hva.extend_from_slice(&extra_name);
    for _ in 0..4 {
        animated_hva.extend_from_slice(&one_hva[40..88]);
    }
    let source = |include_hva: bool| {
        let mut map = BTreeMap::from([
            ("tank.vxl".into(), body.clone()),
            ("tank.hva".into(), animated_hva.clone()),
            ("tanktur.vxl".into(), voxel_bytes()),
            ("tankwo.vxl".into(), body.clone()),
            ("tankwo.hva".into(), animated_hva.clone()),
            ("unit.pal".into(), vec![10; 768]),
        ]);
        if include_hva {
            map.insert("tanktur.hva".into(), voxel_hva());
        }
        Source(map)
    };
    assert!(VisualAssets::load(&config, &source(false), AssetLimits::default()).is_err());
    let mut missing_turret = source(true);
    missing_turret.0.remove("tanktur.vxl");
    assert!(VisualAssets::load(&config, &missing_turret, AssetLimits::default()).is_ok());
    let missing = VisualAssets::load(&explicit, &missing_turret, AssetLimits::default())
        .err()
        .expect("a declared turret must stop assembly before entering play");
    assert!(missing.to_string().contains("tanktur.vxl"), "{missing}");
    assert!(VisualAssets::load(&explicit, &source(true), AssetLimits::default()).is_ok());
    let mut missing_main = source(true);
    missing_main.0.remove("tank.vxl");
    assert!(VisualAssets::load(&config, &missing_main, AssetLimits::default()).is_err());
    let mut missing_alt = source(true);
    missing_alt.0.remove("tankwo.vxl");
    missing_alt.0.remove("tankwo.hva");
    let mut without_alternate =
        VisualAssets::load(&config, &missing_alt, AssetLimits::default()).unwrap();
    let tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let idle = VisualPose::Idle { elapsed_frames: 0 };
    let plain = without_alternate
        .resolve_frame_variant_on_ramp(&config, &tank, idle, None, false)
        .unwrap();
    let fallback = without_alternate
        .resolve_frame_variant_on_ramp(&config, &tank, idle, None, true)
        .unwrap();
    assert!(Arc::ptr_eq(&plain.frame, &fallback.frame));
    let mut assets = VisualAssets::load(&config, &source(true), AssetLimits::default()).unwrap();
    assert!(assets.has_layer(tank.template_id, 0));
    assert!(!assets.has_layer(tank.template_id, 1));
    let pose = VisualPose::Moving { elapsed_frames: 3 };
    assert!(assets.resolve_layer(&config, &tank, 0, pose).is_ok());
    let normal = assets
        .resolve_frame_variant_on_ramp(&config, &tank, pose, None, false)
        .unwrap();
    let alternate = assets
        .resolve_frame_variant_on_ramp(&config, &tank, pose, None, true)
        .unwrap();
    assert!(!Arc::ptr_eq(&normal.frame, &alternate.frame));
    let normal_again = assets
        .resolve_frame_variant_on_ramp(&config, &tank, pose, None, false)
        .unwrap();
    assert!(Arc::ptr_eq(&normal.frame, &normal_again.frame));
}

#[cfg(feature = "window")]
#[test]
fn visible_seat_masks_are_local_to_loaded_optional_voxel_parts() {
    let c = compile_ini("r", "[Entity:Tank]\n[Entity:Host]\nContainer.Capacity=1\n").unwrap();
    let guest = c.symbols.template("Tank").unwrap().0;
    let ini = "[Visual:Host]\nKind=VXL\nImage=tank.vxl\nHVA=tank.hva\nPalette=unit.pal\nVisibleSeat=0,0,0,0\n\
        [Visual:Tank]\nKind=VXL\nImage=tank.vxl\nPalette=unit.pal\nVoxelParts=yes\n";
    let mut config = VisualConfig::compile("v", ini, &c.rules, &c.symbols).unwrap();
    // The second cell requires an owner's-only turret rather than the default
    // generated public one. Both share a model, but not a visibility policy.
    let region = format!(
        "{ini}[Layer:Tank:Private]\nKind=VXL\nImage=tanktur.vxl\nHVA=tanktur.hva\nPalette=unit.pal\nFacing=Turret\nWhen.Audience=Owner\n"
    );
    config
        .regions
        .push(VisualConfig::compile("v", &region, &c.rules, &c.symbols).unwrap());
    config
        .region_index
        .insert(engine_map::CellCoord { x: 1, y: 0 }, 0);
    let mut source = Source(BTreeMap::from([
        ("tank.vxl".into(), voxel_bytes()),
        ("tank.hva".into(), voxel_hva()),
        ("tanktur.vxl".into(), voxel_bytes()),
        ("tanktur.hva".into(), voxel_hva()),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    for (loaded, expected) in [(false, 0b01), (true, 0b11)] {
        if loaded {
            source.0.insert("tankbarl.vxl".into(), voxel_bytes());
            source.0.insert("tankbarl.hva".into(), voxel_hva());
        }
        let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
        assert_eq!(assets.seat_layers(guest), expected);
        {
            let (_, local) = assets.at(&config, 1, 0);
            assert!(local.has_layer(guest, 0));
            assert_eq!(local.seat_layers(guest), expected & !1);
        }
        assert_eq!(assets.seat_layers(guest), expected);
    }
}

#[test]
fn generated_parts_count_toward_the_layer_limit() {
    let compiled = rules();
    let base =
        "[Visual:Tank]\nKind=VXL\nImage=tank.vxl\nHVA=tank.hva\nPalette=unit.pal\nVoxelParts=yes\n";
    for (count, valid) in [(62, true), (63, false), (64, false)] {
        let mut text = base.to_owned();
        for index in 0..count {
            text.push_str(&format!(
                "[Layer:Tank:L{index:02}]\nKind=SHP\nImage=l{index}.shp\nPalette=unit.pal\n"
            ));
        }
        assert_eq!(
            VisualConfig::compile("v", &text, &compiled.rules, &compiled.symbols).is_ok(),
            valid,
            "{count} explicit layers"
        );
    }
}
