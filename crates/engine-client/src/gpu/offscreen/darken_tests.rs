// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    geometry::{self, CacheStats},
    sprite::{SpriteFrame, SpriteInstance, SpriteScene},
    terrain::TerrainIndex,
};
use engine_render_proto::{Handle, RenderFramePacket, TerrainPacket};
use std::collections::BTreeSet;

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_darken_multiplies_masked_destination_and_respects_depth() {
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [20.0; 2],
    };
    let terrain = TerrainPacket::default();
    let index = TerrainIndex::new(&terrain);
    let static_geometry = StaticGeometry::new(&terrain, &CacheStats::default());
    let instance = |id, frame: SpriteFrame| SpriteInstance {
        entity: Handle(id),
        frame: Arc::new(frame),
        position: [0.0; 3],
        opacity: 1.0,
        tint: [1.0; 3],
        lighting: [1.0; 4],
        primary: false,
        pickable: false,
        pick_through: true,
        band: Default::default(),
        depth_offset: 0.0,
        color_mask: [0; 3],
        ignore_fog: false,
    };
    let body = SpriteFrame::new(
        8,
        1,
        0,
        0,
        vec![
            255, 255, 255, 255, 220, 100, 40, 255, 40, 100, 220, 255, 220, 100, 40, 255, 220, 100,
            40, 255, 220, 100, 40, 255, 40, 100, 220, 255, 0, 0, 0, 0,
        ],
        vec![0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 0.0],
    );
    let mask = |alpha: [u8; 8], rgb: [u8; 3]| {
        let rgba = alpha
            .into_iter()
            .flat_map(|a| [rgb[0], rgb[1], rgb[2], a])
            .collect();
        SpriteFrame::new(8, 1, 0, 0, rgba, vec![1.0; 8]).with_darken()
    };
    let mut underlay = instance(
        4,
        SpriteFrame::new(2, 1, 7, 0, vec![255; 8], vec![0.0; 2]).with_sort_adjust(-1),
    );
    underlay.opacity = 0.4;
    let scene = SpriteScene {
        instances: vec![
            instance(1, body),
            underlay,
            instance(2, mask([255, 255, 0, 255, 255, 0, 0, 128], [255, 23, 99])),
            instance(3, mask([0, 0, 0, 0, 255, 0, 255, 0], [4, 250, 11])),
        ],
    };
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
    for format in [
        wgpu::TextureFormat::Rgba8UnormSrgb,
        wgpu::TextureFormat::Rgba8Unorm,
    ] {
        let pixels = pollster::block_on(render_profile(
            &camera,
            &static_geometry,
            &geometry,
            1,
            false,
            0.4,
            ProfileStyle {
                format,
                ..ProfileStyle::STANDARD
            },
        ))
        .unwrap()
        .rgba;
        let p = |x: usize| &pixels[(10 * 20 + x) * 4..(10 * 20 + x + 1) * 4];
        assert!((126..=129).contains(&p(10)[0]), "white: {:?}", p(10));
        assert!(
            p(11)[0] < p(15)[0] && p(11)[1] < p(15)[1] && p(11)[2] < p(15)[2],
            "colored: {:?} {:?}",
            p(11),
            p(15)
        );
        if format.is_srgb() {
            assert_eq!(p(12), [40, 100, 220, 255], "zero alpha mask");
        } else {
            assert!(p(12)[2] > p(12)[0], "zero alpha mask");
        }
        assert_eq!(p(13), p(15), "nearer body occludes shadow");
        assert!(
            p(14)[0] < p(11)[0],
            "overlapping read-only shadows compound"
        );
        assert_eq!(
            p(16),
            &[p(11)[2], p(11)[1], p(11)[0], p(11)[3]],
            "mask RGB must not tint target"
        );
        assert!(
            p(17)[0] < p(18)[0] && p(17)[0] > 0,
            "partial mask reduces target"
        );
        assert!(
            (162..=164).contains(&p(17)[3]),
            "darken preserves destination alpha"
        );
        assert_eq!(p(17)[3], p(18)[3], "darken does not change alpha");
        assert_eq!(
            p(19),
            [0, 0, 0, 102],
            "clear retains custom alpha and black RGB"
        );
    }
}
