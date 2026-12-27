// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn sample() -> (VxlFile, HvaFile, Palette) {
    let mut bytes = b"Voxel Animation\0".to_vec();
    for value in [0_u32, 1, 1, 28] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let mut name = [0_u8; 16];
    name[..4].copy_from_slice(b"body");
    bytes.extend_from_slice(&name);
    bytes.extend_from_slice(&[0; 12]);
    for value in [0_i32, 7, 0, 0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[0, 2, 10, 0, 0, 0, 2, 1, 1, 50, 0, 1]);
    for value in [0_u32, 8, 16] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&1.0_f32.to_le_bytes());
    for value in [
        1.0_f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
    ] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    for value in [-4.0_f32, -4.0, 0.0, 4.0, 4.0, 8.0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[2, 1, 2, 4]);
    let vxl = VxlFile::from_bytes_bounded(&bytes, DECODE_LIMITS).unwrap();
    let identity = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let mut moved = identity;
    moved[3] = 3.0;
    let hva = HvaFile {
        frame_count: 2,
        section_count: 1,
        section_names: vec!["body".into()],
        transforms: vec![identity, moved],
    };
    let palette = Palette::from_rgb(|index| [index, 0, 255 - index]);
    (vxl, hva, palette)
}

#[test]
fn posed_voxel_raster_changes_geometry_and_validates_scale() {
    let (vxl, hva, palette) = sample();
    let base = rasterize(&vxl, &hva, &palette, 0, 0).unwrap();
    let mut pose = super::pose::VoxelPose::flat(0);
    pose.pitch = 8192;
    pose.barrel_pivot = [2, 0, 0];
    pose.scale_percent = 150;
    let angled = rasterize_with_pose(&vxl, &hva, &palette, 0, 0, None, Some(pose)).unwrap();
    assert_ne!(base, angled);
    pose.scale_percent = 0;
    assert_eq!(
        rasterize_with_pose(&vxl, &hva, &palette, 0, 0, None, Some(pose)),
        Err(VoxelError::InvalidGeometry)
    );
}

#[test]
fn posed_light_modes_reach_the_raster_and_clamp_short_vpl() {
    let (mut vxl, hva, palette) = sample();
    let vpl = vpl_fixture(false);
    let mut pose = pose::VoxelPose::flat(0);
    pose.pitch = 8192;
    pose.roll = -4096;
    let prepared = pose::PreparedPose::new(pose);
    let diffuse_pages = lighting::pages(LightingMode::Diffuse, 4, 0, Some(&prepared));
    let highlight_pages = lighting::pages(LightingMode::BlinnPhong, 4, 0, Some(&prepared));
    let normal = (0..245)
        .find(|&i| diffuse_pages[i] != highlight_pages[i])
        .unwrap() as u8;
    for voxel in &mut vxl.limbs[0].voxels {
        voxel.normal_index = normal;
    }
    let diffuse = rasterize_with_mode(
        &vxl,
        &hva,
        &palette,
        0,
        0,
        Some((&vpl, LightingMode::Diffuse)),
        Some(pose),
    )
    .unwrap();
    let highlight = rasterize_with_mode(
        &vxl,
        &hva,
        &palette,
        0,
        0,
        Some((&vpl, LightingMode::BlinnPhong)),
        Some(pose),
    )
    .unwrap();
    assert!(diffuse.rgba != highlight.rgba);
    let mut short = vec![0_u8; 16 + 768 + 256];
    short[8..12].copy_from_slice(&1_u32.to_le_bytes());
    short[(16 + 768)..].fill(42);
    let short = VplFile::from_bytes(&short).unwrap();
    let rendered = rasterize_with_mode(
        &vxl,
        &hva,
        &palette,
        0,
        0,
        Some((&short, LightingMode::BlinnPhong)),
        Some(pose),
    )
    .unwrap();
    assert!(
        rendered
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[0] == 42 && pixel[3] == 255)
    );
}

#[test]
fn depth_writes_preserve_near_winner_for_mirrored_and_near_tie_order() {
    let mut canvas = Canvas {
        compound: false,
        width: 1,
        height: 1,
        origin: [0, 0],
        rgba: vec![0; 4],
        depth: vec![f32::NEG_INFINITY],
        tie: vec![0],
        current_rank: 1,
        work: 10,
    };
    let near = [200, 0, 0, 255];
    let far = [0, 0, 200, 255];
    for (first, second) in [(0, 1), (1, 0)] {
        canvas.depth[0] = f32::NEG_INFINITY;
        let samples = [(-0.00001, far), (0.00001, near)];
        canvas.write(0, 0, samples[first].0, samples[first].1);
        canvas.write(0, 0, samples[second].0, samples[second].1);
        assert_eq!(canvas.rgba, near);
    }
    // A genuinely nearer sample in the same limb wins even if its
    // traversal rank is lower and the separation is only one f32 step.
    canvas.depth[0] = f32::NEG_INFINITY;
    canvas.current_rank = 2;
    canvas.write(0, 0, 1., far);
    canvas.current_rank = 1;
    canvas.write(0, 0, 1.0_f32.next_up(), near);
    assert_eq!(canvas.rgba, near);
    canvas.depth[0] = f32::NEG_INFINITY;
    canvas.write(0, 0, 1., near);
    canvas.write(0, 0, 1., far);
    assert_eq!(
        canvas.rgba, near,
        "exact ties retain stable traversal order"
    );
}

#[test]
fn mirrored_voxel_rasters_use_camera_side_for_equal_depth_ties() {
    let (mut vxl, hva, palette) = sample();
    let mut overlapping = vxl.limbs[0].voxels[0];
    overlapping.color_index = 70;
    vxl.limbs[0].voxels.push(overlapping);
    let mut views = Vec::new();
    for yaw in [8192, 40960] {
        let front = rasterize(&vxl, &hva, &palette, 0, yaw).unwrap();
        vxl.limbs[0].voxels.reverse();
        let reverse = rasterize(&vxl, &hva, &palette, 0, yaw).unwrap();
        assert_eq!(
            front.rgba, reverse.rgba,
            "equal-depth tie must not depend on source span order at yaw {yaw}"
        );
        vxl.limbs[0].voxels.reverse();
        views.push(front);
    }
    assert_ne!(views[0], views[1]);
}

#[test]
fn mirrored_adjacent_voxels_keep_occlusion_when_span_order_changes() {
    let (mut vxl, hva, palette) = sample();
    let mut adjacent = vxl.limbs[0].voxels[0];
    adjacent.x = 1;
    adjacent.color_index = 70;
    vxl.limbs[0].voxels = vec![vxl.limbs[0].voxels[0], adjacent];
    let mut visible = Vec::new();
    for yaw in [8192, 40960] {
        let image = rasterize(&vxl, &hva, &palette, 0, yaw).unwrap();
        vxl.limbs[0].voxels.reverse();
        let reverse = rasterize(&vxl, &hva, &palette, 0, yaw).unwrap();
        assert_eq!(image.rgba, reverse.rgba);
        vxl.limbs[0].voxels.reverse();
        let counts = [10, 70].map(|red| {
            image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| pixel[0] == red && pixel[3] == 255)
                .count()
        });
        visible.push(counts);
    }
    assert_ne!(
        visible[0], visible[1],
        "the camera-facing voxel changes across the mirrored view"
    );
}

#[cfg(feature = "window")]
#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_voxel_diffuse_and_highlight_pixels_render_offscreen() {
    use crate::{
        Camera,
        geometry::{self, CacheStats, StaticGeometry},
        sprite::{SpriteFrame, SpriteInstance, SpriteScene},
        terrain::TerrainIndex,
    };
    use engine_render_proto::{Handle, RenderFramePacket, TerrainPacket};
    use std::{collections::BTreeSet, sync::Arc};
    let (mut vxl, hva, palette) = sample();
    let vpl = vpl_fixture(false);
    let mut pose = pose::VoxelPose::flat(8192);
    pose.pitch = 4096;
    pose.roll = -4096;
    let prepared = pose::PreparedPose::new(pose);
    let diffuse_pages = lighting::pages(LightingMode::Diffuse, 4, pose.yaw, Some(&prepared));
    let highlight_pages = lighting::pages(LightingMode::BlinnPhong, 4, pose.yaw, Some(&prepared));
    let normal = (0..245)
        .find(|&i| diffuse_pages[i] != highlight_pages[i])
        .unwrap() as u8;
    for voxel in &mut vxl.limbs[0].voxels {
        voxel.normal_index = normal;
    }
    let camera = Camera {
        center: [0.; 2],
        zoom: 3.,
        size: [64.; 2],
    };
    let terrain = TerrainPacket::default();
    let index = TerrainIndex::new(&terrain);
    let cached = StaticGeometry::new(&terrain, &CacheStats::default());
    let packet = RenderFramePacket::default();
    let mut images = Vec::new();
    for mode in [LightingMode::Diffuse, LightingMode::BlinnPhong] {
        let image = rasterize_with_mode(
            &vxl,
            &hva,
            &palette,
            0,
            pose.yaw,
            Some((&vpl, mode)),
            Some(pose),
        )
        .unwrap();
        let frame = Arc::new(SpriteFrame::new(
            image.width,
            image.height,
            image.offset_x,
            image.offset_y,
            image.rgba,
            image.depth,
        ));
        let scene = SpriteScene {
            instances: vec![SpriteInstance {
                entity: Handle(1),
                frame,
                position: [0.; 3],
                opacity: 1.,
                tint: [1.; 3],
                lighting: [1.; 4],
                primary: false,
                pickable: false,
                pick_through: true,
                band: Default::default(),
                depth_offset: 0.0,
                color_mask: [0; 3],
                ignore_fog: false,
            }],
        };
        let draw = geometry::build_with_sprites(
            &camera,
            &index,
            &cached,
            (&packet, &[], &scene),
            &BTreeSet::new(),
            None,
            &[],
        );
        images.push(
            pollster::block_on(crate::gpu::render_offscreen(&camera, &cached, &draw)).unwrap(),
        );
    }
    assert!(
        images[0] != images[1],
        "drawn diffuse and highlight pixels differ"
    );
}

mod projection;

fn vpl_fixture(zero: bool) -> VplFile {
    let mut bytes = vec![0_u8; 16 + 768 + 32 * 256];
    bytes[8..12].copy_from_slice(&32_u32.to_le_bytes());
    for page in 0..32 {
        for index in 0..256 {
            bytes[16 + 768 + page * 256 + index] = if zero { 0 } else { (page + 16) as u8 };
        }
    }
    VplFile::from_bytes(&bytes).unwrap()
}

#[test]
fn vpl_shading_precedes_palette_remap_and_varies_by_facing_and_normal_mode() {
    let (mut vxl, hva, _) = sample();
    let palette = Palette::from_rgb(|index| {
        if index == 27 {
            [231, 17, 9]
        } else {
            [index, 0, 255 - index]
        }
    });
    let vpl = vpl_fixture(false);
    let raw = rasterize(&vxl, &hva, &palette, 0, 0).unwrap();
    let shaded = rasterize_with_lighting(&vxl, &hva, &palette, 0, 0, Some(&vpl)).unwrap();
    let turned = rasterize_with_lighting(&vxl, &hva, &palette, 0, 16384, Some(&vpl)).unwrap();
    assert!(
        raw.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[3] == 255 && (p[0] == 10 || p[0] == 50))
    );
    assert!(shaded.rgba.as_chunks::<4>().0.contains(&[231, 17, 9, 255]));
    assert!(
        shaded
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[3] == 0 || *p == [231, 17, 9, 255])
    );
    assert!(turned.rgba.as_chunks::<4>().0.contains(&[26, 0, 229, 255]));
    vxl.limbs[0].normals_mode = 2;
    let ts = rasterize_with_lighting(&vxl, &hva, &palette, 0, 0, Some(&vpl)).unwrap();
    assert!(ts.rgba.as_chunks::<4>().0.contains(&[19, 0, 236, 255]));
    let mut single_page = vec![42_u8; 16 + 768 + 256];
    single_page[8..12].copy_from_slice(&1_u32.to_le_bytes());
    let single_page = VplFile::from_bytes(&single_page).unwrap();
    let clamped = rasterize_with_lighting(&vxl, &hva, &palette, 0, 0, Some(&single_page)).unwrap();
    assert!(clamped.rgba.as_chunks::<4>().0.contains(&[42, 0, 213, 255]));
    let empty =
        rasterize_with_lighting(&vxl, &hva, &palette, 0, 0, Some(&vpl_fixture(true))).unwrap();
    assert!(empty.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 0));
    assert!(empty.depth.iter().all(|&z| z == f32::NEG_INFINITY));
}

#[test]
fn zero_vpl_result_erases_a_farther_voxel_before_the_frame_becomes_transparent() {
    let p = |x, y, depth| Point { x, y, depth };
    let triangle = |depth| [p(0.0, 0.0, depth), p(4.0, 0.0, depth), p(0.0, 4.0, depth)];
    let mut canvas = Canvas {
        compound: false,
        width: 4,
        height: 4,
        origin: [0, 0],
        rgba: vec![0; 64],
        depth: vec![f32::NEG_INFINITY; 16],
        tie: vec![0; 16],
        current_rank: 0,
        work: 100,
    };
    canvas.triangle(triangle(1.0), [10, 0, 0, 255]).unwrap();
    canvas.triangle(triangle(2.0), [0, 0, 0, 0]).unwrap();
    canvas.triangle(triangle(1.5), [20, 0, 0, 255]).unwrap();
    assert_eq!(&canvas.rgba[..4], &[0, 0, 0, 0]);
    assert_eq!(canvas.depth[0], 2.0);
}

#[test]
fn heading_quantization_wraps_and_raster_changes_with_rotation_and_hva() {
    assert_eq!(
        (
            facing_index(0),
            facing_index(1023),
            facing_index(1024),
            facing_index(64512)
        ),
        (0, 0, 1, 0)
    );
    let (vxl, hva, palette) = sample();
    let first = rasterize(&vxl, &hva, &palette, 0, 0).unwrap();
    let repeated = rasterize(&vxl, &hva, &palette, 0, 0).unwrap();
    let turned = rasterize(&vxl, &hva, &palette, 0, 16384).unwrap();
    let translated = rasterize(&vxl, &hva, &palette, 1, 0).unwrap();
    assert_eq!(first, repeated);
    assert!(
        first
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] == 255)
    );
    assert_ne!(
        (first.rgba.as_slice(), first.offset_x, first.offset_y),
        (turned.rgba.as_slice(), turned.offset_x, turned.offset_y)
    );
    assert_ne!(
        (first.offset_x, first.offset_y),
        (translated.offset_x, translated.offset_y)
    );
    assert_eq!(
        first.depth.len(),
        first.width as usize * first.height as usize
    );
    for (pixel, depth) in first.rgba.as_chunks::<4>().0.iter().zip(&first.depth) {
        assert_eq!(pixel[3] == 0, *depth == f32::NEG_INFINITY);
    }
}

#[test]
fn cardinal_body_projection_uses_retail_camera_axes_and_limb_zero_scaled_translation() {
    let identity = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let project = |p, m, s, h| camera(heading_point(p, m, s, h));
    let southeast = project([4.0, 0.0, 0.0], &identity, 1.0, (1.0, 0.0));
    assert!((southeast.x - 4.0 * f32::from_bits(0x3f35_4bfb)).abs() < 0.00001);
    assert!((southeast.y + 4.0 * f32::from_bits(0xbeb4_d24b)).abs() < 0.00001);
    assert!((southeast.depth - 4.0 * f32::from_bits(0x3f1c_80e9)).abs() < 0.00001);
    let southwest = project([4.0, 0.0, 0.0], &identity, 1.0, (0.0, 1.0));
    assert!((southwest.x + 4.0 * f32::from_bits(0x3f34_bdcf)).abs() < 0.00001);
    assert!((southwest.y - 4.0 * f32::from_bits(0x3eb5_6087)).abs() < 0.00001);
    assert!((southwest.depth + 4.0 * f32::from_bits(0xbf1c_fc05)).abs() < 0.00001);
    assert!(southeast.x > 0.0 && southeast.y > 0.0);
    assert!(southwest.x < 0.0 && southwest.y > 0.0);

    let translated = [1.0, 0.0, 0.0, 6.0, 0.0, 1.0, 0.0, -4.0, 0.0, 0.0, 1.0, 2.0];
    let moved = project([1.0, 2.0, 3.0], &translated, 0.5, (1.0, 0.0));
    let expected = project([4.0, 0.0, 4.0], &identity, 1.0, (1.0, 0.0));
    assert!((moved.x - expected.x).abs() < 0.00001);
    assert!((moved.y - expected.y).abs() < 0.00001);
    assert!((moved.depth - expected.depth).abs() < 0.00001);
}

#[test]
fn closer_triangle_wins_independently_of_submission_order() {
    let p = |x, y, depth| Point { x, y, depth };
    let triangle = |depth| [p(0.0, 0.0, depth), p(4.0, 0.0, depth), p(0.0, 4.0, depth)];
    let mut a = Canvas {
        compound: false,
        width: 4,
        height: 4,
        origin: [0, 0],
        rgba: vec![0; 64],
        depth: vec![f32::NEG_INFINITY; 16],
        tie: vec![0; 16],
        current_rank: 0,
        work: 100,
    };
    let mut b = Canvas {
        compound: false,
        width: 4,
        height: 4,
        origin: [0, 0],
        rgba: vec![0; 64],
        depth: vec![f32::NEG_INFINITY; 16],
        tie: vec![0; 16],
        current_rank: 0,
        work: 100,
    };
    a.triangle(triangle(1.0), [10, 0, 0, 255]).unwrap();
    a.triangle(triangle(2.0), [20, 0, 0, 255]).unwrap();
    b.triangle(triangle(2.0), [20, 0, 0, 255]).unwrap();
    b.triangle(triangle(1.0), [10, 0, 0, 255]).unwrap();
    assert_eq!(a.rgba, b.rgba);
    assert_eq!(a.depth, b.depth);
    assert_eq!(&a.rgba[..4], &[20, 0, 0, 255]);
    assert_eq!(a.depth[0], 2.0);
}

#[test]
fn invalid_names_transforms_frames_and_dimensions_fail_before_allocation() {
    let (mut vxl, mut hva, palette) = sample();
    let body = rasterize(&vxl, &hva, &palette, 0, 0).unwrap();
    let shadow = rasterize_shadow(&vxl, &hva, 0, 0, ShadowSlope::default(), 1.0).unwrap();
    hva.section_names[0] = "other".into();
    assert_eq!(rasterize(&vxl, &hva, &palette, 0, 0).unwrap(), body);
    assert_eq!(
        rasterize_shadow(&vxl, &hva, 0, 0, ShadowSlope::default(), 1.0).unwrap(),
        shadow
    );
    let (mut another, _, _) = sample();
    let mut limb = another.limbs.pop().unwrap();
    limb.name = "turret".into();
    vxl.limbs.push(limb);
    vxl.limb_count = 2;
    hva.section_count = 2;
    hva.section_names.push("turret".into());
    hva.transforms.insert(1, hva.transforms[0]);
    hva.transforms.push(hva.transforms[2]);
    assert_eq!(
        rasterize(&vxl, &hva, &palette, 0, 0),
        Err(VoxelError::SectionMismatch)
    );
    assert_eq!(
        rasterize_shadow(&vxl, &hva, 0, 0, ShadowSlope::default(), 1.0),
        Err(VoxelError::SectionMismatch)
    );
    let (mut vxl, mut hva, palette) = sample();
    assert_eq!(
        rasterize(&vxl, &hva, &palette, 2, 0),
        Err(VoxelError::InvalidFrame)
    );
    hva.transforms[0][0] = f32::NAN;
    assert_eq!(
        rasterize(&vxl, &hva, &palette, 0, 0),
        Err(VoxelError::InvalidGeometry)
    );
    hva.transforms[0][0] = 1.0;
    vxl.limbs[0].bounds = [-400.0, -400.0, -400.0, 400.0, 400.0, 400.0];
    assert_eq!(
        rasterize(&vxl, &hva, &palette, 0, 0),
        Err(VoxelError::PixelBudget)
    );
}
