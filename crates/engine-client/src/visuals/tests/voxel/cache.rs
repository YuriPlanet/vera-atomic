// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A colour material can change without invalidating a geometrically
//! identical shadow. Picking and exact support are independent consumers.
use super::{Source, entity, rules, voxel_bytes, voxel_hva};
use crate::{
    Camera,
    sprite::{self, SpriteInstance, SpriteScene},
    terrain::TerrainIndex,
    visuals::{AssetLimits, VisualAssets, VisualConfig, VisualPose, VoxelOverrides},
};
use engine_render_proto::{Handle, TerrainPacket};
use std::{collections::BTreeMap, sync::Arc};

#[test]
fn ini_materials_share_only_matching_voxel_receivers_and_pick_on_demand() {
    let compiled = rules();
    let ini = "[Visual:Tank]
Kind=VXL
Image=body.vxl
HVA=body.hva
Palette=unit.pal
Shadow=yes

[Visual:Plan]
Kind=VXL
Image=body.vxl
HVA=body.hva
Palette=other.pal
Shadow=yes
";
    let config = VisualConfig::compile("v", ini, &compiled.rules, &compiled.symbols).unwrap();
    let source = Source(BTreeMap::from([
        ("body.vxl".into(), voxel_bytes()),
        ("body.hva".into(), voxel_hva()),
        ("unit.pal".into(), vec![10; 768]),
        ("other.pal".into(), vec![20; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let tank = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let plan = entity(compiled.symbols.template("Plan").unwrap().0, false);
    let idle = VisualPose::Idle { elapsed_frames: 0 };
    let a = assets.resolve_frame(&config, &tank, idle).unwrap();
    let b = assets.resolve_frame(&config, &plan, idle).unwrap();
    let mask = a.shadow.unwrap();
    assert!(Arc::ptr_eq(&mask, b.shadow.as_ref().unwrap()));
    assert!(!Arc::ptr_eq(&a.frame, &b.frame));
    for overrides in [
        VoxelOverrides {
            body_rock: Some([0, 2048]),
            ..Default::default()
        },
        VoxelOverrides {
            ground_gradient: Some([3000, 0]),
            ..Default::default()
        },
    ] {
        let posed = assets
            .resolve_frame_with_voxel(&config, &tank, idle, None, false, overrides)
            .unwrap();
        assert!(!Arc::ptr_eq(&mask, &posed.shadow.unwrap()));
        assert!(!Arc::ptr_eq(&a.frame, &posed.frame));
    }

    let camera = Camera {
        center: [0.; 2],
        zoom: 1.,
        size: [128.; 2],
    };
    let terrain = TerrainIndex::new(&TerrainPacket::default());
    let scene = SpriteScene {
        instances: vec![SpriteInstance {
            entity: Handle(31),
            frame: a.frame.clone(),
            position: [0.; 3],
            opacity: 1.,
            tint: [1.; 3],
            lighting: [1.; 4],
            primary: true,
            pickable: true,
            pick_through: false,
            band: Default::default(),
            depth_offset: 0.,
            color_mask: [0; 3],
            ignore_fog: false,
        }],
    };
    let budget = a.frame.cached_bytes();
    assert!(a.frame.valid() && mask.valid());
    assert!(mask.has_support());
    assert!(sprite::pick(&camera, &terrain, &scene, [1., 1.]).is_none());
    assert!(a.frame.voxel_request().is_some());
    let position = |x: u32, y: u32| {
        [
            64.5 + a.frame.offset_x as f32 + x as f32,
            64.5 + a.frame.offset_y as f32 + y as f32,
        ]
    };
    // The one-pixel border must not be pickable even inside the bbox.
    assert!(sprite::pick(&camera, &terrain, &scene, position(0, 0)).is_none());
    assert!(a.frame.voxel_request().is_none());
    let i = a
        .frame
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .position(|p| p[3] != 0)
        .unwrap() as u32;
    assert_eq!(
        sprite::pick(
            &camera,
            &terrain,
            &scene,
            position(i % a.frame.width, i / a.frame.width)
        ),
        Some(Handle(31))
    );
    assert_eq!(budget, a.frame.cached_bytes());
    assert!(b.frame.voxel_request().is_some());
    assert!(mask.voxel_request().is_some());
    assert!(mask.support_rows().iter().any(Option::is_some));
    assert!(mask.voxel_request().is_none());
    assert_ne!(a.frame.rgba(), b.frame.rgba());
}
