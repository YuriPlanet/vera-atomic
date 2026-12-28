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
        assert!(g.vxl_fxaa);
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
