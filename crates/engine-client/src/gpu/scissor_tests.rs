// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::sprite::{SpriteFrame, SpriteInstance, SpriteScene};
#[cfg(feature = "app")]
use crate::{sidebar::SidebarDraw, sidebar_render::append_sidebar};
use engine_render_proto::{Handle, TerrainPacket};

#[test]
fn scissor_intersects_target_and_empty_or_invalid_rectangles_skip_world() {
    assert_eq!(
        scissor([-2.0, 1.2, 40.0, 20.8], [32, 16]),
        Some([0, 2, 32, 14])
    );
    assert_eq!(scissor([10.0, 5.0, 2.0, 6.0], [32, 16]), None);
    assert_eq!(scissor([0.0, 0.0, f32::NAN, 6.0], [32, 16]), None);
}

#[test]
#[cfg(feature = "app")]
#[ignore = "requires a graphics adapter"]
fn world_is_clipped_but_later_hud_is_not() {
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [32.0, 32.0],
    };
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let scene = SpriteScene::default();
    let mut geometry = Geometry::empty(&scene);
    append_sidebar(
        &mut geometry,
        &camera,
        &[SidebarDraw::Rect {
            rect: [0.0, 0.0, 32.0, 32.0],
            color: [1.0, 0.0, 0.0, 1.0],
        }],
    );
    geometry.set_world_clip([0.0, 0.0, 16.0, 16.0]);
    append_sidebar(
        &mut geometry,
        &camera,
        &[SidebarDraw::Rect {
            rect: [24.0, 24.0, 32.0, 32.0],
            color: [0.0, 1.0, 0.0, 1.0],
        }],
    );
    let rgba = pollster::block_on(render_offscreen(&camera, &terrain, &geometry)).unwrap();
    let pixel = |x: usize, y: usize| &rgba[(y * 32 + x) * 4..(y * 32 + x + 1) * 4];
    assert_eq!(pixel(4, 4), [255, 0, 0, 255]);
    assert_ne!(pixel(24, 4), [255, 0, 0, 255]);
    assert_eq!(pixel(28, 28), [0, 255, 0, 255]);

    let mut empty = Geometry::empty(&scene);
    append_sidebar(
        &mut empty,
        &camera,
        &[SidebarDraw::Rect {
            rect: [0.0, 0.0, 32.0, 32.0],
            color: [1.0, 0.0, 0.0, 1.0],
        }],
    );
    empty.set_world_clip([4.0, 4.0, 4.0, 4.0]);
    append_sidebar(
        &mut empty,
        &camera,
        &[SidebarDraw::Rect {
            rect: [24.0, 24.0, 32.0, 32.0],
            color: [0.0, 1.0, 0.0, 1.0],
        }],
    );
    let rgba = pollster::block_on(render_offscreen(&camera, &terrain, &empty)).unwrap();
    assert_ne!(&rgba[(4 * 32 + 4) * 4..(4 * 32 + 5) * 4], [255, 0, 0, 255]);
    assert_eq!(
        &rgba[(28 * 32 + 28) * 4..(28 * 32 + 29) * 4],
        [0, 255, 0, 255]
    );
}

#[test]
#[cfg(feature = "app")]
#[ignore = "requires a graphics adapter"]
fn fractional_fit_world_and_sidebar_share_the_same_pixel() {
    use crate::ui_canvas::{CanvasConfig, layout::CanvasLayout};
    let rules =
        engine_schema::compile_ini("demo.ini", include_str!("../bin/support/demo.ini")).unwrap();
    let config = CanvasConfig::compile(
        "modern.ini",
        include_str!("../bin/support/ui-modern-default.ini"),
        &rules.symbols,
    )
    .unwrap();
    let layout = CanvasLayout::resolve(&config, [800, 598], 0).unwrap();
    let side = config
        .nodes
        .iter()
        .find(|node| node.name == "Side")
        .unwrap()
        .id;
    let side = layout.node(side).unwrap().rect;
    assert_eq!(layout.tactical[2], 561.0);
    assert_eq!(side[0], 561.0);
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [800.0, 598.0],
    };
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let scene = SpriteScene::default();
    let mut geometry = Geometry::empty(&scene);
    append_sidebar(
        &mut geometry,
        &camera,
        &[SidebarDraw::Rect {
            rect: [0.0, 0.0, 800.0, 598.0],
            color: [1.0, 0.0, 0.0, 1.0],
        }],
    );
    geometry.set_world_clip(layout.tactical);
    append_sidebar(
        &mut geometry,
        &camera,
        &[SidebarDraw::Rect {
            rect: side,
            color: [0.0, 1.0, 0.0, 1.0],
        }],
    );
    let rgba = pollster::block_on(render_offscreen(&camera, &terrain, &geometry)).unwrap();
    let pixel = |x: usize| &rgba[(100 * 800 + x) * 4..(100 * 800 + x + 1) * 4];
    assert_eq!(pixel(560), [255, 0, 0, 255]);
    assert_eq!(pixel(561), [0, 255, 0, 255]);
}

#[test]
#[cfg(feature = "app")]
#[ignore = "requires a graphics adapter"]
fn bounded_world_geometry_keeps_the_hud_visible() {
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [32.0, 32.0],
    };
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let scene = SpriteScene::default();
    let mut geometry = Geometry::empty(&scene);
    append_sidebar(
        &mut geometry,
        &camera,
        &[SidebarDraw::Rect {
            rect: [0.0, 0.0, 32.0, 32.0],
            color: [1.0, 0.0, 0.0, 1.0],
        }],
    );
    geometry.set_world_clip([0.0, 0.0, 16.0, 32.0]);
    append_sidebar(
        &mut geometry,
        &camera,
        &[SidebarDraw::Rect {
            rect: [16.0, 0.0, 32.0, 32.0],
            color: [0.0, 1.0, 0.0, 1.0],
        }],
    );
    let (bounded, truncated) = geometry.bounded_vertices(6);
    assert!(truncated);
    let rgba = pollster::block_on(render_offscreen(&camera, &terrain, &bounded)).unwrap();
    let pixel = |x: usize| &rgba[(8 * 32 + x) * 4..(8 * 32 + x + 1) * 4];
    assert_eq!(pixel(24), [0, 255, 0, 255]);
    assert_ne!(pixel(4), [255, 0, 0, 255]);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn world_sprites_are_clipped_with_the_same_boundary() {
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [32.0, 32.0],
    };
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let scene = SpriteScene {
        instances: vec![SpriteInstance {
            entity: Handle(1),
            frame: Arc::new(SpriteFrame::new(
                32,
                32,
                -16,
                -16,
                vec![255; 32 * 32 * 4],
                vec![0.0; 32 * 32],
            )),
            position: [0.0, 0.0, 0.0],
            opacity: 1.0,
            tint: [1.0; 3],
            primary: true,
            pickable: false,
            pick_through: false,
        }],
    };
    let mut geometry = Geometry::empty(&scene);
    geometry.set_world_clip([0.0, 0.0, 16.0, 32.0]);
    let rgba = pollster::block_on(render_offscreen(&camera, &terrain, &geometry)).unwrap();
    let pixel = |x: usize| &rgba[(8 * 32 + x) * 4..(8 * 32 + x + 1) * 4];
    assert_eq!(pixel(4), [255, 255, 255, 255]);
    assert_ne!(pixel(24), [255, 255, 255, 255]);
}
