// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! VXL material ownership and compositing, tested against unfiltered pixels.
use super::*;
use crate::sprite::{SpriteFrame, SpriteInstance, SpriteScene};
use engine_render_proto::{Handle, TerrainPacket};
use std::sync::Arc;

pub(super) fn item(id: u64, frame: impl Into<Arc<SpriteFrame>>) -> SpriteInstance {
    SpriteInstance {
        entity: Handle(id),
        position: [2., 2., 0.],
        opacity: 1.,
        tint: [1.; 3],
        lighting: [1.; 4],
        frame: frame.into(),
        primary: true,
        pickable: true,
        pick_through: false,
        band: Default::default(),
        depth_offset: 0.,
        color_mask: [0; 3],
        ignore_fog: false,
    }
}
fn scene(voxel: bool) -> SpriteScene {
    let base = SpriteFrame::new(
        64,
        48,
        -32,
        -24,
        [20, 48, 90, 255].repeat(64 * 48),
        vec![-3.; 64 * 48],
    );
    let pixels = (0..40 * 28)
        .flat_map(|i| {
            let x = i % 40;
            let y = i / 40;
            let alpha = if x < y + 6 { 255 } else { 0 };
            [240, 200, 40, alpha]
        })
        .collect();
    let mut body = SpriteFrame::new(40, 28, -20, -14, pixels, vec![1.; 40 * 28]);
    body.voxel = voxel;
    let above = |offset, alpha| {
        SpriteFrame::new(
            3,
            28,
            offset,
            -14,
            [30, 220, 10, alpha].repeat(84),
            vec![3.; 84],
        )
    };
    SpriteScene {
        instances: vec![
            item(1, base),
            item(2, body),
            item(3, above(-12, 255)),
            item(4, above(-4, 128)),
            item(5, above(3, 255).with_darken()),
        ],
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_fxaa_searches_both_ends_of_a_step_and_respects_the_sample_mask() {
    let gpu = TestRenderer::new();
    let camera = Camera {
        center: [0., 60.],
        size: [64., 64.],
        zoom: 1.,
    };
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    for transpose in [false, true] {
        let xy = |x, y| if transpose { (y, x) } else { (x, y) };
        // Each ten-row band has a horizontal edge at row 5. The first three
        // probes have identical 3x3 neighbourhoods but different endpoints.
        let pixels = (0..64 * 64)
            .flat_map(|i| {
                let (x, y) = xy(i % 64, i / 64);
                // Isolated stripes would get the full subpixel offset if the
                // absolute (dark blue) or relative (near white) gate failed.
                if (40..50).contains(&y) {
                    return [0, 0, if y == 45 { 60 } else { 0 }, 255];
                }
                if y >= 60 {
                    let gray = if y == 62 { 236 } else { 255 };
                    return [gray, gray, gray, 255];
                }
                let white = match y {
                    4 | 54 => x >= 46,
                    5 | 55 => x >= 30,
                    14 => x >= 35,
                    15 => x >= 19,
                    35 => !(27..=28).contains(&x),
                    _ => y % 10 >= 5,
                };
                let value = if white ^ (y >= 50) { 255 } else { 0 };
                [value, value, value, 255]
            })
            .collect();
        let mut body = SpriteFrame::new(64, 64, -32, -32, pixels, vec![1.; 64 * 64]);
        body.voxel = true;
        // A shadow invalidates the two dark texels of the fourth probe's
        // 4.5-pixel search sample. They must not create a false endpoint.
        let (w, h) = xy(2, 1);
        let (x, y) = xy(-5, 3);
        let shadow = SpriteFrame::new(
            w as u32,
            h as u32,
            x,
            y,
            [0, 0, 0, 255].repeat(2),
            vec![3.; 2],
        );
        let scene = SpriteScene {
            instances: vec![item(1, body), item(2, shadow.with_darken())],
        };
        let mut g = Geometry::empty(&scene);
        g.vxl_fxaa = true;
        let check = |image: &[u8], row, expected: [u8; 3]| {
            let (x, y) = xy(32, row);
            let pixel = image.as_chunks::<4>().0[(y * 64 + x) as usize];
            assert!(
                pixel.iter().zip(expected).all(|(v, e)| v.abs_diff(e) <= 1) && pixel[3] == 255,
                "transpose={transpose}, ({x},{y}) {pixel:?}, expected {expected:?}"
            );
        };
        let image = gpu.render(&camera, &terrain, &g);
        // In linear RGB the 2.5 tap has 1/4 white, hence luma 1/2.
        // The ends are at 4.5 and 18.5, so the offset is 0.5 - 4.5/23.
        check(&image, 5, [217; 3]);
        check(&image, 15, [251; 3]); // nearer end has the wrong polarity
        check(&image, 25, [251; 3]); // only the subpixel offset
        check(&image, 35, [251; 3]); // blocked search sample
        check(&image, 45, [0, 0, 60]); // Rec. 709 luma below 1/16
        check(&image, 55, [166; 3]); // inverse edge reaches the first end at 2.5
        check(&image, 62, [236; 3]); // contrast below 1/8 of peak luma

        // Clip away both steps without changing the local neighbourhood.
        let (left, top) = xy(30, 0);
        let (right, bottom) = xy(46, 64);
        g.set_world_clip([left, top, right, bottom].map(|p| p as f32));
        check(&gpu.render(&camera, &terrain, &g), 5, [251; 3]);
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_fxaa_affects_only_visible_voxels_and_never_the_overlay_or_sprites() {
    let gpu = TestRenderer::new();
    let camera = Camera {
        center: [0., 60.],
        size: [64., 48.],
        zoom: 1.,
    };
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let scene_voxel = scene(true);
    let scene_other = scene(false);
    let render = |scene: &SpriteScene, enabled: bool, occluded: bool, post: bool| {
        let mut g = Geometry::empty(scene);
        assert!(!g.vxl_fxaa);
        g.vxl_fxaa = enabled;
        if occluded {
            use engine_render_proto::fog::{FogMode, FogView};
            g.set_fog(Some(crate::geometry::FogRender::new(
                FogView {
                    observer: 0,
                    allied_houses: 1,
                    mode: FogMode::ShroudAndFog,
                    min: [0, 0],
                    width: 4,
                    height: 4,
                    cells: vec![1; 16].into(),
                },
                [0; 3],
                0.5,
            )));
        }
        if post {
            // A zero-area wave still has to preserve the colour and material targets.
            let vertex = crate::geometry::wave::Sample {
                pos: [0.; 4],
                fog_phase: [0.; 4],
                displacement: [0.; 4],
                tint: [0.; 4],
            };
            g.append_wave(&[vertex; 3]);
        }
        g.set_world_clip([4., 4., 58., 44.]);
        #[cfg(feature = "app")]
        if post {
            use crate::{sidebar::SidebarDraw, sidebar_render::append_sidebar};
            append_sidebar(
                &mut g,
                &camera,
                &[
                    SidebarDraw::Rect {
                        rect: [0., 22., 64., 23.],
                        color: [1., 0., 1., 1.],
                    },
                    SidebarDraw::Backdrop {
                        rect: [48., 0., 60., 6.],
                        sigma: 80,
                    },
                    SidebarDraw::Rect {
                        rect: [0., 25., 64., 26.],
                        color: [0., 0., 1., 1.],
                    },
                ],
            );
        }
        gpu.render(&camera, &terrain, &g)
    };
    for post in [false, true] {
        let before = render(&scene_voxel, false, false, post);
        let after = render(&scene_voxel, true, false, post);
        assert_eq!(
            before,
            render(&scene_other, true, false, post),
            "SHP-only scene changed"
        );
        assert_eq!(
            render(&scene_voxel, true, true, post),
            render(&scene_voxel, false, true, post),
            "remembered voxels must be left untouched"
        );
        let mut count = 0;
        for (i, (a, b)) in before
            .as_chunks::<4>()
            .0
            .iter()
            .zip(after.as_chunks::<4>().0)
            .enumerate()
        {
            if a != b {
                let (x, y) = (i % 64, i / 64);
                assert_eq!(
                    a,
                    &[240, 200, 40, 255],
                    "unexpected change at {x},{y}: {a:?}->{b:?}"
                );
                assert!(
                    b[0] < a[0] && b[3] == a[3],
                    "expected a softened edge at {x},{y}: {a:?}->{b:?}"
                );
                count += 1;
            }
        }
        assert!(
            count > 10 && count < 150,
            "filtered {count} pixels, post={post}"
        );
    }
}
