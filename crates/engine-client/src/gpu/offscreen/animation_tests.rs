// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    geometry::{self, CacheStats},
    sprite::{SpriteFrame, SpriteInstance, SpriteScene},
    terrain::TerrainIndex,
};
use engine_render_proto::{Handle, RenderFramePacket, TerrainPacket};

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_animation_opacity_sort_and_depth_are_independent() {
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [20.0; 2],
    };
    let packet = TerrainPacket::default();
    let index = TerrainIndex::new(&packet);
    let terrain = StaticGeometry::new(&packet, &CacheStats::default());
    let frame = RenderFramePacket::default();
    let item = |id, position, offset_y, depth, sort, rgb: [u8; 3], opacity| SpriteInstance {
        entity: Handle(id),
        position,
        opacity,
        tint: [1.0; 3],
        lighting: [1.0; 4],
        primary: true,
        pickable: true,
        pick_through: false,
        band: Default::default(),
        depth_offset: 0.0,
        color_mask: [0; 3],
        ignore_fog: false,
        frame: Arc::new(
            SpriteFrame::new(
                1,
                1,
                0,
                offset_y,
                vec![rgb[0], rgb[1], rgb[2], 255],
                vec![depth],
            )
            .with_sort_adjust(sort),
        ),
    };
    let render = |scene: &SpriteScene| {
        let geometry = geometry::build_with_sprites(
            &camera,
            &index,
            &terrain,
            (&frame, &[], scene),
            &Default::default(),
            None,
            &[],
        );
        let pixels = pollster::block_on(render_offscreen(&camera, &terrain, &geometry)).unwrap();
        pixels[(10 * 20 + 10) * 4..(10 * 20 + 11) * 4].to_vec()
    };
    // Different anchors, identical pixel depth: default opaque order is submission order.
    let red = item(1, [0.5, 0.5, 0.0], -15, -15.0, 0, [255, 0, 0], 1.0);
    let blue = item(2, [0.0; 3], 0, 0.0, 0, [0, 0, 255], 1.0);
    assert_eq!(
        render(&SpriteScene {
            instances: vec![red.clone(), blue.clone()]
        }),
        [0, 0, 255, 255]
    );
    let mut red_sorted = red.clone();
    red_sorted.frame = Arc::new((*red.frame).clone().with_sort_adjust(4));
    assert_eq!(
        render(&SpriteScene {
            instances: vec![red_sorted.clone(), blue.clone()]
        }),
        [255, 0, 0, 255]
    );
    assert_eq!(
        crate::sprite::pick(
            &camera,
            &index,
            &SpriteScene {
                instances: vec![red_sorted, blue.clone()]
            },
            [10.5, 10.5]
        ),
        Some(Handle(1))
    );
    let near = item(3, [0.5, 0.5, 0.0], -15, -14.0, 0, [255, 0, 0], 1.0);
    let mut blue_sorted = blue.clone();
    blue_sorted.frame = Arc::new((*blue.frame).clone().with_sort_adjust(100));
    assert_eq!(
        render(&SpriteScene {
            instances: vec![near, blue_sorted]
        }),
        [255, 0, 0, 255]
    );
    let mut last = 0;
    for opacity in [0.25, 0.5, 0.75] {
        let overlay = item(4, [0.0; 3], 0, 1.0, 0, [0, 0, 255], opacity);
        let pixel = render(&SpriteScene {
            instances: vec![red.clone(), overlay],
        });
        assert!(pixel[2] > last, "opacity={opacity}: {pixel:?}");
        last = pixel[2];
    }
}
