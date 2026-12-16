// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    geometry::{CacheStats, StaticGeometry},
    gpu::render_offscreen,
};
use engine_render_proto::TerrainPacket;

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_trail_pixels_fade_and_obey_world_clip() {
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [128.0, 128.0],
    };
    let sprites = crate::sprite::SpriteScene::default();
    let mut trails = Impacts::default();
    let point = |x| Sample {
        point: Point {
            x: x * (1_i64 << 32),
            y: 0,
            z: 0,
        },
        frame: 0,
    };
    trails.trails.insert(
        Handle(1),
        Trail {
            style: crate::visuals::TrailStyle {
                color: [255, 160, 80],
                ticks: 10,
                width: 6,
                spacing: 64,
                depth_bias: 0,
            },
            samples: VecDeque::from([point(-1), point(1)]),
            teleport_seq: None,
        },
    );
    let render = |frame, clip| {
        let mut draws = Geometry::empty(&sprites);
        trails.append_trails(&mut draws, frame);
        if clip {
            draws.set_world_clip([0.0, 0.0, 64.0, 128.0]);
        }
        pollster::block_on(render_offscreen(&camera, &terrain, &draws)).unwrap()
    };
    let bright = render(0, false);
    let faded = render(5, false);
    let clipped = render(0, true);
    let energy = |pixels: &[u8], x_range: std::ops::Range<usize>| -> u64 {
        (0..128)
            .flat_map(|y| x_range.clone().map(move |x| (y * 128 + x) * 4))
            .map(|index| {
                u64::from(pixels[index])
                    + u64::from(pixels[index + 1])
                    + u64::from(pixels[index + 2])
            })
            .sum()
    };
    assert!(energy(&bright, 0..128) > energy(&faded, 0..128));
    assert!(energy(&faded, 0..128) > 0);
    assert!(energy(&clipped, 0..64) > 0);
    assert_eq!(energy(&clipped, 64..128), 0);
    assert!(energy(&bright, 64..128) > 0);
}
