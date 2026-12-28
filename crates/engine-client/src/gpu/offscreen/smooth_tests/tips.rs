// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A real, depth-writing hidden neighbour must not swallow the only visible
//! cell or punch detached highlights in the ends of a circular sight mask.
use super::*;

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_smooth_fog_preserves_tiny_clearings_without_detached_tips() {
    const SIDE: u32 = 25;
    let packet = TerrainPacket {
        cells: (0..SIDE as i32)
            .flat_map(|y| {
                (0..SIDE as i32).map(move |x| Cell {
                    x,
                    y,
                    height: 0,
                    blocked: false,
                })
            })
            .collect(),
    };
    let art = TerrainArt {
        palette: None,
        cells: vec![0; packet.cells.len()],
        tiles: vec![tile()],
    };
    let terrain = StaticGeometry::with_art(&packet, &art, &CacheStats::default()).unwrap();
    let gpu = TestRenderer::new();
    for zoom in [0.75, 1.25, 2.] {
        let camera = Camera {
            center: crate::project(12.5, 12.5, 0.),
            zoom,
            size: [600., 340.],
        };
        let cells = packet
            .cells
            .iter()
            .map(|c| if c.x % 4 == 0 && c.y % 4 == 0 { 2 } else { 0 })
            .collect();
        let out = render(&gpu, &camera, &packet, &terrain, map(cells, SIDE));
        assert!(
            rgb(&out, &camera, [12.5, 12.5])[0] > 0,
            "isolated centre at {zoom}"
        );
        assert_eq!(rgb(&out, &camera, [13.5, 12.5]), [0; 3]);
    }
    let camera = Camera {
        center: crate::project(12.5, 12.5, 0.),
        zoom: 1.25,
        size: [1000., 540.],
    };
    let circle = packet
        .cells
        .iter()
        .map(|c| {
            if (c.x - 12).pow(2) + (c.y - 12).pow(2) <= 64 {
                2
            } else {
                0
            }
        })
        .collect();
    let out = render(&gpu, &camera, &packet, &terrain, map(circle, SIDE));
    for [dx, dy] in [[1., 0.], [-1., 0.], [0., 1.], [0., -1.]] {
        let mut minimum = 255u8;
        for i in 0..=100 {
            let t = 6. + i as f32 / 32.;
            let light = rgb(&out, &camera, [12.5 + dx * t, 12.5 + dy * t])[0];
            minimum = minimum.min(light);
            assert!(
                light <= minimum.saturating_add(6),
                "detached light {light} at {dx},{dy} t={t}"
            );
        }
        assert_eq!(minimum, 0);
    }
}
