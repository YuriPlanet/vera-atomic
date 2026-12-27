// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
#[cfg(feature = "app")]
#[ignore = "requires a graphics adapter"]
fn gpu_overlay_texture_respects_transparency_clip_and_vector_order() {
    use crate::{
        sidebar::SidebarDraw,
        sidebar_render::append_sidebar,
        sprite::{SpriteFrame, SpriteScene},
    };
    use engine_render_proto::TerrainPacket;
    let scene = SpriteScene::default();
    let mut geometry = Geometry::empty(&scene);
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [32.0, 32.0],
    };
    let image = Arc::new(SpriteFrame::new(
        2,
        1,
        0,
        0,
        vec![255, 0, 0, 255, 0, 0, 0, 0],
        vec![0.0; 2],
    ));
    append_sidebar(
        &mut geometry,
        &camera,
        &[
            SidebarDraw::Rect {
                rect: [0.0, 0.0, 32.0, 32.0],
                color: [0.0, 0.0, 1.0, 1.0],
            },
            SidebarDraw::Texture {
                rect: [0.0, 0.0, 32.0, 16.0],
                clip: [4.0, 0.0, 32.0, 16.0],
                image,
            },
            SidebarDraw::Rect {
                rect: [8.0, 4.0, 12.0, 8.0],
                color: [0.0, 1.0, 0.0, 1.0],
            },
        ],
    );
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let pixels = pollster::block_on(render_offscreen(&camera, &terrain, &geometry)).unwrap();
    let pixel = |x: usize, y: usize| &pixels[(y * 32 + x) * 4..(y * 32 + x + 1) * 4];
    assert_eq!(pixel(2, 2), [0, 0, 255, 255]);
    assert_eq!(pixel(6, 2), [255, 0, 0, 255]);
    assert_eq!(pixel(10, 5), [0, 255, 0, 255]);
    assert_eq!(pixel(24, 2), [0, 0, 255, 255]);
}
use crate::{
    geometry::{self, CacheStats},
    sprite::{SpriteFrame, SpriteInstance, SpriteScene},
    terrain::TerrainIndex,
};
use engine_render_proto::{
    Cell, Handle, RenderFramePacket, TerrainPacket,
    terrain_art::{TerrainArt, TileImage},
};
use std::collections::BTreeSet;

#[test]
#[cfg(feature = "app")]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_sidebar_and_footprint_overlay_world_in_order() {
    use crate::sidebar::SidebarDraw;
    use crate::sidebar_render::{PreviewCell, append_footprint, append_sidebar};
    let terrain = TerrainPacket {
        cells: vec![Cell {
            x: 0,
            y: 0,
            height: 0,
            blocked: false,
        }],
    };
    let index = TerrainIndex::new(&terrain);
    let cached = StaticGeometry::new(&terrain, &CacheStats::default());
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [80.0; 2],
    };
    let frame = RenderFramePacket::default();
    let mut geometry = geometry::build(
        &camera,
        &index,
        &cached,
        (&frame, &[]),
        &BTreeSet::new(),
        None,
        &[],
    );
    append_footprint(
        &mut geometry,
        &[PreviewCell {
            x: 0,
            y: 0,
            height: 0,
            valid: false,
        }],
    );
    append_sidebar(
        &mut geometry,
        &camera,
        &[SidebarDraw::Rect {
            rect: [35.0, 50.0, 45.0, 60.0],
            color: [0.0, 0.0, 1.0, 1.0],
        }],
    );
    let pixels = pollster::block_on(render_offscreen(&camera, &cached, &geometry)).unwrap();
    let profile = pollster::block_on(profile_offscreen(&camera, &cached, &geometry, 3)).unwrap();
    assert_eq!(profile.rgba, pixels);
    assert_eq!(profile.frame_times.len(), 3);
    assert!(!profile.adapter_name.is_empty());
    assert!(!profile.backend.is_empty());
    assert!(profile.draw_calls.terrain > 0);
    assert!(profile.draw_calls.dynamic > 0);
    assert!(pollster::block_on(profile_offscreen(&camera, &cached, &geometry, 0)).is_err());
    let at = |x: usize, y: usize| &pixels[(y * 80 + x) * 4..(y * 80 + x) * 4 + 4];
    assert_eq!(at(40, 55), [0, 0, 255, 255]);
    assert!(at(30, 55)[0] > at(30, 55)[1]);
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_terrain_sprite_and_alpha_obey_same_pixel_depth_for_pick_and_draw() {
    let mut terrain_depth = vec![29; 60 * 30];
    for row in terrain_depth.as_chunks_mut::<60>().0 {
        row[30..].fill(1);
    }
    let art = TerrainArt {
        palette: None,
        cells: vec![0],
        tiles: vec![TileImage {
            indices: None,
            ramp: None,
            width: 60,
            height: 30,
            offset_x: 0,
            offset_y: 0,
            rgba: [0, 255, 0, 255].repeat(60 * 30),
            depth: terrain_depth,
        }],
    };
    let mut rgba = [255, 0, 0, 255].repeat(60 * 30);
    let depth = vec![0.0; 60 * 30];
    for y in 0..30 {
        for x in 0..60 {
            if (20..25).contains(&x) {
                rgba[(y * 60 + x) * 4 + 3] = 0;
            }
        }
    }
    for height in [0_i16, 1] {
        let terrain = TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height,
                blocked: false,
            }],
        };
        let scene = SpriteScene {
            instances: vec![SpriteInstance {
                entity: Handle(17),
                frame: Arc::new(SpriteFrame::new(
                    60,
                    30,
                    -30,
                    -15,
                    rgba.clone(),
                    depth.clone(),
                )),
                position: [0.5, 0.5, f32::from(height) * (13.0 / 32.0)],
                opacity: 1.0,
                tint: [1.0; 3],
                lighting: [1.0; 4],
                primary: true,
                pickable: true,
                pick_through: false,
                band: Default::default(),
                depth_offset: 0.0,
                color_mask: [0; 3],
                ignore_fog: false,
            }],
        };
        let camera = Camera {
            center: [0.0, 15.0 - f32::from(height) * 15.0],
            zoom: 1.0,
            size: [120.0, 60.0],
        };
        let index = TerrainIndex::with_art(&terrain, &art).unwrap();
        let static_geometry =
            StaticGeometry::with_art(&terrain, &art, &CacheStats::default()).unwrap();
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
        let pixels =
            pollster::block_on(render_offscreen(&camera, &static_geometry, &geometry)).unwrap();
        let at = |x: usize, y: usize| &pixels[(y * 120 + x) * 4..(y * 120 + x) * 4 + 4];
        assert_eq!(at(35, 25), [255, 0, 0, 255]);
        assert_eq!(at(80, 25), [0, 255, 0, 255]);
        assert_eq!(at(52, 25), [0, 255, 0, 255]);
        assert_eq!(
            crate::sprite::pick(&camera, &index, &scene, [35.0, 25.0]),
            Some(Handle(17))
        );
        assert_eq!(
            crate::sprite::pick(&camera, &index, &scene, [80.0, 25.0]),
            None
        );
        assert_eq!(
            crate::sprite::pick(&camera, &index, &scene, [52.0, 25.0]),
            None
        );
    }
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_transparent_pick_matches_gpu_blend_order_and_depth_tests() {
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [20.0; 2],
    };
    let terrain = TerrainPacket::default();
    let index = TerrainIndex::new(&terrain);
    let static_geometry = StaticGeometry::new(&terrain, &CacheStats::default());
    let item =
        |id, position, offset_y, color: [u8; 3], alpha: [u8; 3], depth: [f32; 3], opacity| {
            let rgba = alpha
                .into_iter()
                .flat_map(|a| [color[0], color[1], color[2], a])
                .collect();
            SpriteInstance {
                entity: Handle(id),
                frame: Arc::new(SpriteFrame::new(3, 1, 0, offset_y, rgba, depth.into())),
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
            }
        };
    let render = |scene: &SpriteScene| {
        let frame = RenderFramePacket::default();
        let geometry = geometry::build_with_sprites(
            &camera,
            &index,
            &static_geometry,
            (&frame, &[], scene),
            &BTreeSet::new(),
            None,
            &[],
        );
        pollster::block_on(render_offscreen(&camera, &static_geometry, &geometry)).unwrap()
    };
    let mixed = SpriteScene {
        instances: vec![
            item(
                1,
                [0.0; 3],
                0,
                [0, 0, 255],
                [128, 0, 128],
                [0.0, 0.0, -1.0],
                1.0,
            ),
            item(2, [0.0; 3], 0, [255, 0, 0], [255; 3], [0.0; 3], 1.0),
        ],
    };
    let pixels = render(&mixed);
    let frame = RenderFramePacket::default();
    let mixed_geometry = geometry::build_with_sprites(
        &camera,
        &index,
        &static_geometry,
        (&frame, &[], &mixed),
        &BTreeSet::new(),
        None,
        &[],
    );
    let profile = pollster::block_on(profile_offscreen(
        &camera,
        &static_geometry,
        &mixed_geometry,
        2,
    ))
    .unwrap();
    assert_eq!(profile.rgba, pixels);
    assert_eq!(profile.draw_calls.opaque_sprites, 1);
    assert_eq!(profile.draw_calls.transparent_sprites, 1);
    assert_eq!(profile.world_upload_bytes, 2 * 84);
    let at = |x: usize| &pixels[(10 * 20 + x) * 4..(10 * 20 + x) * 4 + 4];
    assert!(at(10)[0] > 50 && at(10)[2] > 50);
    assert_eq!(at(11), [255, 0, 0, 255]);
    assert_eq!(at(12), [255, 0, 0, 255]);
    assert_eq!(
        crate::sprite::pick(&camera, &index, &mixed, [10.5, 10.5]),
        Some(Handle(1))
    );
    assert_eq!(
        crate::sprite::pick(&camera, &index, &mixed, [11.5, 10.5]),
        Some(Handle(2))
    );
    assert_eq!(
        crate::sprite::pick(&camera, &index, &mixed, [12.5, 10.5]),
        Some(Handle(2))
    );
    let transparent = SpriteScene {
        instances: vec![
            item(3, [0.0; 3], 0, [255, 0, 0], [255; 3], [100.0; 3], 0.5),
            item(
                4,
                [0.5, 0.5, 0.0],
                -15,
                [0, 0, 255],
                [255; 3],
                [0.0; 3],
                0.5,
            ),
        ],
    };
    let pixels = render(&transparent);
    let pixel = &pixels[(10 * 20 + 10) * 4..(10 * 20 + 10) * 4 + 4];
    assert!(pixel[2] > pixel[0]);
    assert_eq!(
        crate::sprite::pick(&camera, &index, &transparent, [10.5, 10.5]),
        Some(Handle(4))
    );
    let mut red = item(5, [0.0; 3], 0, [255; 3], [255; 3], [0.0; 3], 1.0);
    red.tint = [1.0, 0.0, 0.0];
    let tinted = SpriteScene {
        instances: vec![red],
    };
    let pixels = render(&tinted);
    assert_eq!(
        &pixels[(10 * 20 + 10) * 4..(10 * 20 + 10) * 4 + 4],
        &[255, 0, 0, 255]
    );
    assert_eq!(
        crate::sprite::pick(&camera, &index, &tinted, [10.5, 10.5]),
        Some(Handle(5))
    );
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_surface_effect_is_composited_beneath_transparent_and_opaque_sprites() {
    use crate::geometry::Vertex;

    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [20.0; 2],
    };
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let scene = SpriteScene {
        instances: [(1, 0, 0.5), (2, 2, 1.0)]
            .into_iter()
            .map(|(id, offset, opacity)| SpriteInstance {
                entity: Handle(id),
                position: [0.0; 3],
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
                frame: Arc::new(SpriteFrame::new(
                    1,
                    1,
                    offset,
                    0,
                    vec![255, 0, 0, 255],
                    vec![0.0],
                )),
            })
            .collect(),
    };
    let mut geometry = Geometry::empty(&scene);
    let corners = [[-1.0, -1.0], [4.0, -1.0], [4.0, 3.0], [-1.0, 3.0]];
    geometry.append_surface_effect(&[0, 1, 2, 0, 2, 3].map(|index| Vertex {
        position: corners[index],
        color: [0.0, 0.0, 1.0, 1.0],
        depth: -1.0,
    }));
    let pixels = pollster::block_on(render_offscreen(&camera, &terrain, &geometry)).unwrap();
    let pixel = |x: usize| pixels.as_chunks::<4>().0[10 * 20 + x];
    let blend = pixel(10);
    assert!(blend[0] > 50 && blend[2] > 50, "{blend:?}");
    assert_eq!(pixel(11), [0, 0, 255, 255]);
    assert_eq!(pixel(12), [255, 0, 0, 255]);
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_fractional_zoom_uses_the_same_tile_pixels_as_cpu_picking() {
    let terrain = TerrainPacket {
        cells: (-4..=4)
            .flat_map(|y| {
                (-4..=4).map(move |x| Cell {
                    x,
                    y,
                    height: 0,
                    blocked: false,
                })
            })
            .collect(),
    };
    let mut rgba = vec![0; 60 * 30 * 4];
    for y in 0..30 {
        let width = if y < 15 { 4 * (y + 1) } else { 4 * (29 - y) };
        for x in (60 - width) / 2..(60 + width) / 2 {
            rgba[(y * 60 + x) * 4..(y * 60 + x) * 4 + 4].copy_from_slice(&[192, 96, 32, 255]);
        }
    }
    let art = TerrainArt {
        palette: None,
        cells: vec![0; terrain.cells.len()],
        tiles: vec![TileImage {
            indices: None,
            ramp: None,
            width: 60,
            height: 30,
            offset_x: 0,
            offset_y: 0,
            rgba,
            depth: vec![15; 60 * 30],
        }],
    };
    let index = TerrainIndex::with_art(&terrain, &art).unwrap();
    let static_geometry = StaticGeometry::with_art(&terrain, &art, &CacheStats::default()).unwrap();
    let camera = Camera {
        center: [0.25, 0.25],
        zoom: 1.5,
        size: [80.0; 2],
    };
    let geometry = geometry::build(
        &camera,
        &index,
        &static_geometry,
        (&RenderFramePacket::default(), &[]),
        &BTreeSet::new(),
        None,
        &[],
    );
    let pixels =
        pollster::block_on(render_offscreen(&camera, &static_geometry, &geometry)).unwrap();
    for y in 20..60 {
        for x in 20..60 {
            let screen = [x as f32 + 0.5, y as f32 + 0.5];
            assert!(
                index.pick_cell(&camera, screen).is_some(),
                "CPU gap at {x},{y}"
            );
            assert_eq!(
                &pixels[(y * 80 + x) * 4..(y * 80 + x) * 4 + 4],
                &[192, 96, 32, 255],
                "GPU gap at {x},{y}"
            );
        }
    }
}

#[test]
#[cfg(feature = "app")]
#[ignore = "requires a graphics adapter"]
fn gpu_tooltip_composites_only_inside_the_box_and_before_foreground() {
    use crate::{sidebar::SidebarDraw, sidebar_render::append_sidebar};
    let camera = Camera {
        center: [0., 0.],
        zoom: 1.,
        size: [32., 32.],
    };
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let scene = SpriteScene::default();
    let mut geometry = Geometry::empty(&scene);
    geometry.set_world_clip([0., 0., 32., 32.]);
    append_sidebar(
        &mut geometry,
        &camera,
        &[
            SidebarDraw::Rect {
                rect: [0., 0., 16., 32.],
                color: [1., 0., 0., 1.],
            },
            SidebarDraw::Rect {
                rect: [16., 0., 32., 32.],
                color: [0., 0., 1., 1.],
            },
            SidebarDraw::Backdrop {
                rect: [11., 2., 21., 6.],
                sigma: 80,
            },
            SidebarDraw::Backdrop {
                rect: [10., 6., 22., 26.],
                sigma: 80,
            },
            SidebarDraw::Rect {
                rect: [15., 20., 16., 21.],
                color: [0., 1., 0., 1.],
            },
        ],
    );
    for wave in [false, true] {
        if wave {
            let sample = geometry::wave::Sample {
                pos: [0.; 4],
                fog_phase: [0.; 4],
                displacement: [0.; 4],
                tint: [0.; 4],
            };
            geometry.append_wave(&[sample; 3]);
        }
        let image = pollster::block_on(render_offscreen(&camera, &terrain, &geometry)).unwrap();
        let pixel = |x: usize, y: usize| &image[(y * 32 + x) * 4..(y * 32 + x + 1) * 4];
        assert_eq!(pixel(15, 5), [255, 0, 0, 255]);
        assert_eq!(pixel(16, 26), [0, 0, 255, 255]);
        let p = pixel(15, 14);
        assert!(
            p[0] > p[2] && p[2] > 0 && p[1] == 0,
            "wave={wave} sample={p:?}"
        );
        assert_eq!(pixel(15, 20), [0, 255, 0, 255]);
        assert_ne!(pixel(16, 20)[0], 0);
        assert_eq!(pixel(16, 20)[1], 0);
    }
}
