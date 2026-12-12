// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    geometry::CacheStats,
    sidebar::SidebarDraw,
    sidebar_render::append_sidebar,
    sprite::{SpriteFrame, SpriteScene},
};
use engine_render_proto::TerrainPacket;

#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_cameo_midtones_round_trip_through_srgb_texture() {
    let scene = SpriteScene::default();
    let mut geometry = Geometry::empty(&scene);
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [16.0, 16.0],
    };
    let image = Arc::new(SpriteFrame::new(
        1,
        1,
        0,
        0,
        vec![128, 80, 40, 255],
        vec![0.0],
    ));
    append_sidebar(
        &mut geometry,
        &camera,
        &[SidebarDraw::Cameo {
            rect: [0.0, 0.0, 16.0, 16.0],
            clip: [0.0, 0.0, 16.0, 16.0],
            image,
        }],
    );
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let pixels = pollster::block_on(render_offscreen(&camera, &terrain, &geometry)).unwrap();
    let pixel = &pixels[(8 * 16 + 8) * 4..(8 * 16 + 9) * 4];
    for (&actual, expected) in pixel.iter().zip([128_u8, 80, 40, 255]) {
        assert!(
            actual.abs_diff(expected) <= 1,
            "expected {expected}, got {actual}"
        );
    }
}
