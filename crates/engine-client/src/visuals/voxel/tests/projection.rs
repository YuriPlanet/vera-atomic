// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn projected_shadow_uses_frame_zero_selected_section_and_ground_pose() {
    let (vxl, mut hva, _) = sample();
    let flat = rasterize_shadow(&vxl, &hva, 0, 0, ShadowSlope::default(), 1.0).unwrap();
    assert!(flat.rgba.as_chunks::<4>().0.contains(&[0, 0, 0, 255]));
    hva.transforms[1][3] = 100.0;
    assert_eq!(
        flat,
        rasterize_shadow(&vxl, &hva, 0, 0, ShadowSlope::default(), 1.0).unwrap()
    );
    let air = rasterize_shadow(&vxl, &hva, 0, 0, ShadowSlope::default(), 0.5).unwrap();
    assert!(air.width < flat.width && air.height < flat.height);
    let slope = rasterize_shadow(&vxl, &hva, 0, 0, ShadowSlope { x: 0.5, y: 0.0 }, 1.0).unwrap();
    assert_ne!(flat, slope);
    assert_eq!(
        rasterize_shadow(&vxl, &hva, 1, 0, ShadowSlope::default(), 1.0),
        Err(VoxelError::SectionMismatch)
    );
    assert_eq!(
        rasterize_shadow(
            &vxl,
            &hva,
            0,
            0,
            ShadowSlope {
                x: f32::NAN,
                y: 0.0
            },
            1.0
        ),
        Err(VoxelError::InvalidGeometry)
    );
}

#[test]
fn projected_ground_shadow_depth_lifts_flat_and_ramped_masks_above_ground() {
    let (vxl, hva, _) = sample();
    for slope in [ShadowSlope::default(), ShadowSlope::from_ramp(Some(1))] {
        let shadow = rasterize_shadow(&vxl, &hva, 0, 0, slope, 1.0).unwrap();
        let mut visible = 0;
        for (index, (&depth, pixel)) in shadow
            .depth
            .iter()
            .zip(shadow.rgba.as_chunks::<4>().0)
            .enumerate()
        {
            if pixel[3] != 0 {
                let row = shadow.offset_y as f32 + (index / shadow.width as usize) as f32;
                assert!(
                    depth >= row + 1.0 - 0.0001 && depth < row + 2.0 + 0.0001,
                    "depth {depth}, row {row}"
                );
                visible += 1;
            }
        }
        assert!(visible > 0);
    }
}

#[cfg(feature = "window")]
#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_ground_shadow_darken_survives_terrain_depth_and_respects_hull_depth() {
    use crate::{
        Camera,
        geometry::{self, CacheStats, StaticGeometry},
        sprite::{SpriteFrame, SpriteInstance, SpriteScene},
        terrain::TerrainIndex,
    };
    use engine_render_proto::{Handle, RenderFramePacket, TerrainPacket};
    use std::{collections::BTreeSet, sync::Arc};

    let (vxl, hva, _) = sample();
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [40.0; 2],
    };
    let terrain = TerrainPacket::default();
    let index = TerrainIndex::new(&terrain);
    let static_geometry = StaticGeometry::new(&terrain, &CacheStats::default());
    let instance = |id, frame| SpriteInstance {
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
    for slope in [ShadowSlope::default(), ShadowSlope::from_ramp(Some(1))] {
        let shadow = rasterize_shadow(&vxl, &hva, 0, 0, slope, 1.0).unwrap();
        let mut hull_pixels = vec![0; shadow.rgba.len()];
        let mut hull_depth = vec![f32::NEG_INFINITY; shadow.depth.len()];
        for (i, pixel) in shadow.rgba.as_chunks::<4>().0.iter().enumerate() {
            if pixel[3] != 0 && i % (shadow.width as usize) < shadow.width as usize / 2 {
                hull_pixels[i * 4..i * 4 + 4].copy_from_slice(&[255, 0, 0, 255]);
                hull_depth[i] = shadow.depth[i] + 5.0;
            }
        }
        let ground_depth: Vec<_> = (0..40 * 40)
            .map(|i| -20.0 + (i / 40) as f32 + 0.75)
            .collect();
        let ground = SpriteFrame::new(40, 40, -20, -20, vec![255; 40 * 40 * 4], ground_depth);
        let hull = SpriteFrame::new(
            shadow.width,
            shadow.height,
            shadow.offset_x,
            shadow.offset_y,
            hull_pixels,
            hull_depth,
        );
        let mask = SpriteFrame::new(
            shadow.width,
            shadow.height,
            shadow.offset_x,
            shadow.offset_y,
            shadow.rgba,
            shadow.depth,
        )
        .with_darken();
        let draw = |shadow_enabled| {
            let mut instances = vec![instance(1, ground.clone()), instance(2, hull.clone())];
            if shadow_enabled {
                instances.push(instance(3, mask.clone()));
            }
            let scene = SpriteScene { instances };
            let packet = RenderFramePacket::default();
            let geometry = geometry::build_with_sprites(
                &camera,
                &index,
                &static_geometry,
                (&packet, &[], &scene),
                &BTreeSet::new(),
                None,
                &[],
            );
            pollster::block_on(crate::gpu::render_offscreen(
                &camera,
                &static_geometry,
                &geometry,
            ))
            .unwrap()
        };
        let before = draw(false);
        let after = draw(true);
        let mut hull_count = 0;
        let mut dark_count = 0;
        for (old, new) in before
            .as_chunks::<4>()
            .0
            .iter()
            .zip(after.as_chunks::<4>().0)
        {
            if old[0] > 200 && old[1] < 20 && old[2] < 20 {
                assert_eq!(old, new, "shadow must not darken the nearer hull");
                hull_count += 1;
            }
            if old[0] > 200 && old[1] > 200 && old[2] > 200 && new[0] < 200 {
                dark_count += 1;
            }
        }
        assert!(
            hull_count > 0 && dark_count > 0,
            "hull={hull_count} ground={dark_count}"
        );
    }
}

#[test]
fn map_y_ramps_project_in_the_opposite_model_y_direction() {
    let (vxl, hva, _) = sample();
    let rising = ShadowSlope::from_ramp(Some(2));
    let falling = ShadowSlope::from_ramp(Some(4));
    assert_eq!(rising.x, 0.0);
    assert_eq!(rising.y, -13.0 / 32.0);
    assert_eq!(falling.y, 13.0 / 32.0);
    let up = rasterize_shadow(&vxl, &hva, 0, 0, rising, 1.0).unwrap();
    let down = rasterize_shadow(&vxl, &hva, 0, 0, falling, 1.0).unwrap();
    assert_ne!(up, down);
}

#[test]
fn tilted_hva_projects_upper_voxels_at_their_actual_height() {
    let (mut vxl, mut hva, _) = sample();
    vxl.limbs[0].voxels.truncate(1);
    vxl.limbs[0].voxels[0].z = 1;
    let flat = rasterize_shadow(&vxl, &hva, 0, 0, ShadowSlope::default(), 1.0).unwrap();
    hva.transforms[0][2] = 1.0;
    let tilted = rasterize_shadow(&vxl, &hva, 0, 0, ShadowSlope::default(), 1.0).unwrap();
    assert_ne!(flat.rgba, tilted.rgba);
    assert!(tilted.width > flat.width);
}

#[cfg(feature = "window")]
#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_projected_voxel_ground_slope_and_air_masks_darken_offscreen() {
    use crate::{
        Camera,
        geometry::{self, CacheStats, StaticGeometry},
        sprite::{SpriteFrame, SpriteInstance, SpriteScene},
        terrain::TerrainIndex,
    };
    use engine_render_proto::{Handle, RenderFramePacket, TerrainPacket};
    use std::{collections::BTreeSet, sync::Arc};
    let (vxl, hva, _) = sample();
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [40.0; 2],
    };
    let terrain = TerrainPacket::default();
    let index = TerrainIndex::new(&terrain);
    let static_geometry = StaticGeometry::new(&terrain, &CacheStats::default());
    let instance = |id, frame| SpriteInstance {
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
    let mut outputs = Vec::new();
    for (slope, scale) in [
        (ShadowSlope::default(), 1.),
        (ShadowSlope::from_ramp(Some(1)), 1.),
        (ShadowSlope::default(), 0.5),
    ] {
        let shadow = rasterize_shadow(&vxl, &hva, 0, 0, slope, scale).unwrap();
        let background = SpriteFrame::new(
            40,
            40,
            -20,
            -20,
            vec![255; 40 * 40 * 4],
            vec![-100.0; 40 * 40],
        );
        let mask = SpriteFrame::new(
            shadow.width,
            shadow.height,
            shadow.offset_x,
            shadow.offset_y,
            shadow.rgba,
            shadow.depth,
        )
        .with_darken();
        let scene = SpriteScene {
            instances: vec![instance(1, background), instance(2, mask)],
        };
        let packet = RenderFramePacket::default();
        let geometry = geometry::build_with_sprites(
            &camera,
            &index,
            &static_geometry,
            (&packet, &[], &scene),
            &BTreeSet::new(),
            None,
            &[],
        );
        let pixels = pollster::block_on(crate::gpu::render_offscreen(
            &camera,
            &static_geometry,
            &geometry,
        ))
        .unwrap();
        assert!(pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[0] < 200));
        outputs.push(pixels);
    }
    assert_ne!(outputs[0], outputs[1]);
    assert_ne!(outputs[0], outputs[2]);
}
