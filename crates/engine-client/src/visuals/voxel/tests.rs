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
fn closer_triangle_wins_independently_of_submission_order() {
    let p = |x, y, depth| Point { x, y, depth };
    let triangle = |depth| [p(0.0, 0.0, depth), p(4.0, 0.0, depth), p(0.0, 4.0, depth)];
    let mut a = Canvas {
        width: 4,
        height: 4,
        origin: [0, 0],
        rgba: vec![0; 64],
        depth: vec![f32::NEG_INFINITY; 16],
        work: 100,
    };
    let mut b = Canvas {
        width: 4,
        height: 4,
        origin: [0, 0],
        rgba: vec![0; 64],
        depth: vec![f32::NEG_INFINITY; 16],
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
    hva.section_names[0] = "other".into();
    assert_eq!(
        rasterize(&vxl, &hva, &palette, 0, 0),
        Err(VoxelError::SectionMismatch)
    );
    hva.section_names[0] = "body".into();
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
