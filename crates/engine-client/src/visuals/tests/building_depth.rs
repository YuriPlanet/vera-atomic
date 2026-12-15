// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{Camera, sprite, terrain::TerrainIndex};
use engine_render_proto::TerrainPacket;

const POINTS: [[f32; 2]; 3] = [[16.5, 16.5], [17.5, 16.5], [18.5, 16.5]];

fn fixture() -> (VisualConfig, Source, [Entity; 2]) {
    let compiled = compile_ini(
        "rules.ini",
        "[Entity:Building]\nFootprint=Rect(2,1)\n[Entity:Unit]\n",
    )
    .unwrap();
    let text = "[Visual:Building]\nKind=SHP\nImage=body.shp\nPalette=unit.pal\n\
        DepthMode=Building\nZShapePointMove=-168,-425\n\
        [Layer:Building:Top]\nKind=SHP\nImage=top.shp\nPalette=unit.pal\n\
        DepthMode=Building\nDepthOffset=1\n\
        [Visual:Unit]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nDepthMode=Flat\nDepthBias=4\n";
    let config =
        VisualConfig::compile("visuals.ini", text, &compiled.rules, &compiled.symbols).unwrap();
    let mut body = shp_frames(&[[4, 1]]);
    body[2..6].copy_from_slice(&[4, 0, 2, 0]);
    body[16] = 3;
    body.truncate(32);
    body.extend_from_slice(&[6, 0, 1, 1, 1, 1]);
    let mut top = shp_frames(&[[2, 1]]);
    top[8..10].copy_from_slice(&1_u16.to_le_bytes());
    top[32..].fill(3);
    let mut unit = shp_frames(&[[3, 1]]);
    unit[32..].fill(2);
    let mut sha = shp_frames(&[[3, 1]]);
    sha[8..10].copy_from_slice(&2_i16.to_le_bytes());
    sha[10..12].copy_from_slice(&(-5_i16).to_le_bytes());
    sha[16] = 3; // The RLE flag of the container does not apply to a depth surface.
    sha[32..].copy_from_slice(&[97, 33, 0]);
    let mut palette = vec![0; 768];
    palette[3] = 63;
    palette[7] = 63;
    palette[11] = 63;
    let source = Source(BTreeMap::from([
        ("body.shp".into(), body),
        ("top.shp".into(), top),
        ("unit.shp".into(), unit),
        ("buildngz.sha".into(), sha),
        ("unit.pal".into(), palette),
    ]));
    let units =
        ["Building", "Unit"].map(|name| entity(compiled.symbols.template(name).unwrap().0, false));
    (config, source, units)
}

fn scene() -> (Camera, sprite::SpriteScene) {
    let (config, source, [building, unit]) = fixture();
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let body = assets.resolve_frame(&config, &building, pose).unwrap();
    let top = assets.resolve_layer(&config, &building, 0, pose).unwrap();
    let unit = assets.resolve_frame(&config, &unit, pose).unwrap();
    assert_eq!(body.frame.depth(), [34.0, 1.0, 2.0, 2.0]);
    assert_eq!(top.frame.depth(), [2.0, 3.0]);
    let instance = |id, visual: ResolvedVisual, primary| sprite::SpriteInstance {
        entity: Handle(id),
        frame: visual.frame,
        position: [0.0; 3],
        opacity: visual.opacity,
        tint: [1.0; 3],
        lighting: [1.0; 4],
        primary,
        pickable: true,
        pick_through: false,
        band: Default::default(),
        depth_offset: 0.0,
        ignore_fog: false,
    };
    (
        Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [32.0; 2],
        },
        sprite::SpriteScene {
            instances: vec![
                instance(2, unit, true),
                instance(1, body, true),
                instance(1, top, false),
            ],
        },
    )
}

#[test]
fn building_zshape_aligns_footprint_and_layers_and_changes_pick_per_pixel() {
    let (camera, scene) = scene();
    let terrain = TerrainIndex::new(&TerrainPacket::default());
    assert_eq!(
        POINTS.map(|point| sprite::pick(&camera, &terrain, &scene, point)),
        [Some(Handle(1)), Some(Handle(2)), Some(Handle(2))],
    );
}

#[test]
fn building_zshape_checks_pixel_budget_and_payload_before_decoding() {
    let (config, mut source, _) = fixture();
    let limits = AssetLimits {
        max_decoded_pixels: 5,
        ..AssetLimits::default()
    };
    let reason = VisualAssets::load(&config, &source, limits).err().unwrap();
    assert_eq!(reason.source, "buildngz.sha");
    assert!(reason.message.contains("presentation budget"), "{reason:?}");

    let sha = source.0.get_mut("buildngz.sha").unwrap();
    sha.truncate(34);
    let reason = VisualAssets::load(&config, &source, AssetLimits::default())
        .err()
        .unwrap();
    assert!(reason.message.contains("truncated depth frame"));
}

#[test]
fn building_zshape_layer_rejects_a_stale_primary_alignment() {
    let (mut config, source, [building, _]) = fixture();
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    config.defs[building.template_id as usize]
        .as_mut()
        .unwrap()
        .anchor[0] += 1;
    let pose = VisualPose::Idle { elapsed_frames: 0 };
    let reason = assets
        .resolve_layer(&config, &building, 0, pose)
        .err()
        .unwrap();
    assert!(reason.message.contains("primary Building depth"));
}

#[cfg(feature = "window")]
#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_building_zshape_raster_and_pick_choose_the_same_owner_at_each_pixel() {
    use crate::geometry::{self, CacheStats, StaticGeometry};
    use engine_render_proto::RenderFramePacket;
    use std::collections::BTreeSet;

    let (camera, scene) = scene();
    let terrain = TerrainPacket::default();
    let index = TerrainIndex::new(&terrain);
    let static_geometry = StaticGeometry::new(&terrain, &CacheStats::default());
    let frame = RenderFramePacket::default();
    let geometry = geometry::build_with_sprites(
        &camera,
        &index,
        &static_geometry,
        (&frame, &[], &scene),
        &BTreeSet::new(),
        None,
        &[],
    );
    let rgba = pollster::block_on(crate::gpu::render_offscreen(
        &camera,
        &static_geometry,
        &geometry,
    ))
    .unwrap();
    for (point, (handle, color)) in POINTS.into_iter().zip([
        (1, [252, 0, 0, 255]),
        (2, [0, 252, 0, 255]),
        (2, [0, 252, 0, 255]),
    ]) {
        let pixel = 4 * (point[1] as usize * 32 + point[0] as usize);
        assert_eq!(
            sprite::pick(&camera, &index, &scene, point),
            Some(Handle(handle))
        );
        assert_eq!(rgba[pixel..pixel + 4], color);
    }
}
