// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{geometry::Draw, sprite::SpriteScene};

#[test]
fn over_budget_vector_labels_match_cached_srgb_and_straight_alpha() {
    let scene = SpriteScene::default();
    let camera = Camera {
        center: [0.; 2],
        zoom: 1.,
        size: [160., 96.],
    };
    let color = [240. / 255., 128. / 255., 10. / 255., 0.5];
    let clip = [4., 3., 76., 56.];
    let label = |n| SidebarDraw::ClippedText {
        role: FontRole::Group,
        origin: [0., 0.],
        text: "0".repeat(n),
        color,
        scale: 2.,
        clip,
    };
    let render = |draw| {
        let mut geometry = Geometry::empty(&scene);
        append_sidebar(&mut geometry, &camera, &[draw]);
        geometry
    };
    let cached = render(label(1));
    assert_eq!(cached.textures.len(), 1);
    let pixels = cached.textures[0].frame.rgba().as_chunks::<4>().0;
    assert!(pixels.contains(&[240, 128, 10, 128]));

    // Use the public draw path. Exceed height, raster width and UTF-8 byte
    // limits individually, including both text variants and a fractional alpha.
    let tall = SidebarDraw::Text {
        origin: [0.; 2],
        text: "0".into(),
        scale: 10,
        color,
    };
    for (draw, bounds) in [
        (tall, [0., 0., 160., 96.]),
        (label(2048), clip),
        (label(4097), clip),
    ] {
        let geometry = render(draw);
        assert!(geometry.textures.is_empty());
        assert!(!geometry.vertices.is_empty());
        for v in &geometry.vertices {
            let [x, y] = camera.screen(v.position);
            assert!((bounds[0]..=bounds[2]).contains(&x));
            assert!((bounds[1]..=bounds[3]).contains(&y));
            // The low channel also exercises the linear segment of the sRGB curve.
            for (actual, expected) in
                v.color
                    .into_iter()
                    .zip([0.8713671, 0.2158605, 0.00303527, 128. / 255.])
            {
                assert!((actual - expected).abs() < 0.000001, "{:?}", v.color);
            }
        }
    }
}

#[test]
fn clipped_text_uses_shared_advance_and_never_draws_outside_parent() {
    let scene = SpriteScene::default();
    let mut geometry = Geometry::empty(&scene);
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [100.0, 100.0],
    };
    assert_eq!(measure_text("A中B", 2), 48.0);
    append_sidebar_impl(
        &mut geometry,
        &camera,
        &[SidebarDraw::ClippedText {
            role: crate::ui_canvas::FontRole::Body,
            origin: [0.0, 0.0],
            text: "MMMM".into(),
            color: [1.0; 4],
            scale: 2.0,
            clip: [5.0, 3.0, 17.0, 10.0],
        }],
        false,
        None,
    );
    assert!(!geometry.vertices.is_empty());
    for vertex in &geometry.vertices {
        let [x, y] = camera.screen(vertex.position);
        assert!((5.0..=17.0).contains(&x) && (3.0..=10.0).contains(&y));
    }
}

#[test]
fn fractional_canvas_text_uses_matching_measurement_and_clipping() {
    assert_eq!(measure_scaled_text("A中B", 0.5), 12.0);
    assert_eq!(measure_scaled_text("A中B", 1.5), 36.0);
    let scene = SpriteScene::default();
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [100.0, 100.0],
    };
    for scale in [0.5, 1.5] {
        let mut geometry = Geometry::empty(&scene);
        append_sidebar_impl(
            &mut geometry,
            &camera,
            &[SidebarDraw::ClippedText {
                role: crate::ui_canvas::FontRole::Body,
                origin: [0.0, 0.0],
                text: "MMMM".into(),
                color: [1.0; 4],
                scale,
                clip: [0.0, 0.0, 5.0, 5.0],
            }],
            false,
            None,
        );
        assert!(!geometry.vertices.is_empty());
        for vertex in &geometry.vertices {
            let [x, y] = camera.screen(vertex.position);
            assert!((0.0..=5.0).contains(&x) && (0.0..=5.0).contains(&y));
        }
    }
}

#[test]
fn texture_interleaves_with_vectors_and_clips_uvs() {
    let scene = SpriteScene::default();
    let mut geometry = Geometry::empty(&scene);
    let camera = Camera {
        center: [80.0, 20.0],
        zoom: 2.0,
        size: [100.0, 100.0],
    };
    let image = std::sync::Arc::new(crate::sprite::SpriteFrame::new(
        1,
        1,
        0,
        0,
        vec![255; 4],
        vec![0.0],
    ));
    append_sidebar_impl(
        &mut geometry,
        &camera,
        &[
            SidebarDraw::Rect {
                rect: [0.0, 0.0, 20.0, 20.0],
                color: [1.0; 4],
            },
            SidebarDraw::Texture {
                rect: [0.0, 0.0, 20.0, 20.0],
                clip: [5.0, 5.0, 15.0, 15.0],
                image,
            },
            SidebarDraw::Rect {
                rect: [1.0, 1.0, 3.0, 3.0],
                color: [0.0; 4],
            },
        ],
        false,
        None,
    );
    assert_eq!(
        geometry.commands,
        vec![
            Draw::Dynamic(0..6),
            Draw::Texture(0..1),
            Draw::Dynamic(6..12)
        ]
    );
    assert_eq!(geometry.textures[0].uv, [0.25, 0.25, 0.75, 0.75]);
    let [x, y, _, _] = geometry.textures[0].rect;
    assert_eq!(camera.screen([x, y]), [5.0, 5.0]);
}

#[test]
fn overlay_respects_physical_pixels_and_draws_missing_glyphs() {
    let scene = SpriteScene::default();
    let mut geometry = Geometry::empty(&scene);
    let camera = Camera {
        center: [120.25, 30.75],
        zoom: 1.5,
        size: [100.0, 100.0],
    };
    let draws = [
        SidebarDraw::Rect {
            rect: [2.0, 3.0, 10.0, 6.0],
            color: [1.0; 4],
        },
        SidebarDraw::Text {
            origin: [12.0, 8.0],
            text: "中".to_owned(),
            color: [1.0; 4],
            scale: 1,
        },
    ];
    append_sidebar_impl(&mut geometry, &camera, &draws, false, None);
    assert_eq!(geometry.vertices.len(), 6 + 12 * 6);
    assert_eq!(geometry.commands, vec![Draw::Dynamic(0..78)]);
    for vertex in &geometry.vertices {
        let p = camera.screen(vertex.position);
        assert!((p[0] - p[0].round()).abs() < 0.001);
        assert!((p[1] - p[1].round()).abs() < 0.001);
    }
    let p = camera.screen(geometry.vertices[0].position);
    assert!((p[0] - 2.0).abs() < 0.001 && (p[1] - 3.0).abs() < 0.001);
}

#[test]
fn cameo_is_clipped_and_drawn_between_background_and_foreground() {
    let scene = SpriteScene::default();
    let mut geometry = Geometry::empty(&scene);
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [100.0, 100.0],
    };
    let image = std::sync::Arc::new(crate::sidebar::Cameo::new(
        2,
        1,
        0,
        0,
        vec![128, 80, 40, 255, 128, 80, 40, 255],
        vec![0.0; 2],
    ));
    let draws = [
        SidebarDraw::Rect {
            rect: [0.0, 0.0, 20.0, 20.0],
            color: [0.0, 0.0, 0.0, 1.0],
        },
        SidebarDraw::Cameo {
            rect: [0.0, 0.0, 20.0, 10.0],
            clip: [5.0, 0.0, 15.0, 10.0],
            image,
        },
        SidebarDraw::Rect {
            rect: [6.0, 1.0, 7.0, 2.0],
            color: [0.0, 1.0, 0.0, 1.0],
        },
    ];
    append_sidebar_impl(&mut geometry, &camera, &draws, false, None);
    assert_eq!(
        geometry.commands,
        vec![
            Draw::Dynamic(0..6),
            Draw::Texture(0..1),
            Draw::Dynamic(6..12)
        ]
    );
    assert_eq!(geometry.textures[0].uv, [0.25, 0.0, 0.75, 1.0]);
    assert_eq!(
        &geometry.textures[0].frame.rgba()[0..4],
        &[128, 80, 40, 255]
    );
    assert_eq!(
        camera.screen([geometry.textures[0].rect[0], geometry.textures[0].rect[1]])[0],
        5.0
    );
    assert_eq!(geometry.vertices[6].color, [0.0, 1.0, 0.0, 1.0]);
}

#[test]
fn footprint_uses_each_cell_height_validity_and_overlay_order() {
    let scene = SpriteScene::default();
    let mut geometry = Geometry::empty(&scene);
    append_footprint(
        &mut geometry,
        &[
            PreviewCell {
                x: 0,
                y: 0,
                height: 0,
                valid: true,
            },
            PreviewCell {
                x: 0,
                y: 0,
                height: 2,
                valid: false,
            },
        ],
    );
    assert_eq!(geometry.commands, vec![Draw::Dynamic(0..12)]);
    assert_eq!(
        geometry.vertices[0].position[1] - geometry.vertices[6].position[1],
        30.0
    );
    assert!(geometry.vertices[0].color[1] > geometry.vertices[0].color[0]);
    assert!(geometry.vertices[6].color[0] > geometry.vertices[6].color[1]);
}
