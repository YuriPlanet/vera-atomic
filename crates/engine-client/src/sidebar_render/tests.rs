// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{geometry::Draw, sprite::SpriteScene};

#[test]
fn overlay_respects_physical_pixels_and_draws_missing_glyphs() {
    let scene = SpriteScene::default();
    let mut geometry = Geometry {
        vertices: Vec::new(),
        commands: Vec::new(),
        sprites: &scene,
        depth_range: [0.0, 1.0],
    };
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
    append_sidebar(&mut geometry, &camera, &draws);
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
fn footprint_uses_each_cell_height_validity_and_overlay_order() {
    let scene = SpriteScene::default();
    let mut geometry = Geometry {
        vertices: Vec::new(),
        commands: Vec::new(),
        sprites: &scene,
        depth_range: [0.0, 1.0],
    };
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
