// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn bounded_decode_charges_repeated_limbs_columns_spans_and_voxels() {
    let limits = VxlDecodeLimits {
        max_limbs: 1,
        max_voxels: 3,
        max_columns: 4,
        max_spans: 2,
    };
    let data = minimal_test_vxl();
    let (file, work) = VxlFile::from_bytes_bounded_with_work(&data, limits).unwrap();
    assert_eq!(file.limbs[0].voxels.len(), 3);
    assert_eq!(
        work,
        VxlDecodeWork {
            limbs: 1,
            voxels: 3,
            columns: 4,
            spans: 2
        }
    );
    for insufficient in [
        VxlDecodeLimits {
            max_limbs: 0,
            ..limits
        },
        VxlDecodeLimits {
            max_voxels: 2,
            ..limits
        },
        VxlDecodeLimits {
            max_columns: 3,
            ..limits
        },
        VxlDecodeLimits {
            max_spans: 1,
            ..limits
        },
    ] {
        assert!(VxlFile::from_bytes_bounded(&data, insufficient).is_err());
    }
    let mut repeated = data;
    repeated[20..24].copy_from_slice(&2_u32.to_le_bytes());
    let start = VXL_FILE_HEADER_SIZE + VXL_PALETTE_PAGE_SIZE;
    let header = repeated[start..start + SECTION_HEADER_SIZE].to_vec();
    repeated.splice(
        start + SECTION_HEADER_SIZE..start + SECTION_HEADER_SIZE,
        header,
    );
    let limits = VxlDecodeLimits {
        max_limbs: 2,
        max_voxels: 5,
        max_columns: 8,
        max_spans: 4,
    };
    assert!(VxlFile::from_bytes_bounded(&repeated, limits).is_err());
    assert_eq!(
        VxlFile::from_bytes_bounded(
            &repeated,
            VxlDecodeLimits {
                max_voxels: 6,
                ..limits
            }
        )
        .unwrap()
        .limbs
        .len(),
        2
    );
}

/// Header 0 selects tailer 1 while the file retains one header and two
/// independently sized tailers.
fn make_test_vxl_with_nonidentity_tailer() -> Vec<u8> {
    let mut data = minimal_test_vxl();
    data[24..28].copy_from_slice(&2u32.to_le_bytes());

    let section_header_start = VXL_FILE_HEADER_SIZE + VXL_PALETTE_PAGE_SIZE;
    data[section_header_start + 16..section_header_start + 20].copy_from_slice(&1u32.to_le_bytes());

    let first_tailer_start = data.len() - SECTION_TAILER_SIZE;
    let second_tailer = data[first_tailer_start..].to_vec();
    data.extend_from_slice(&second_tailer);

    let second_tailer_start = first_tailer_start + SECTION_TAILER_SIZE;
    data[second_tailer_start + 12..second_tailer_start + 16].copy_from_slice(&2.5f32.to_le_bytes());
    data[second_tailer_start + 91] = 2;
    data
}

#[test]
fn test_parse_vxl_basic() {
    let vxl: VxlFile = VxlFile::from_bytes(&minimal_test_vxl()).expect("Should parse");
    assert_eq!(vxl.limb_count, 1);
    assert_eq!(vxl.limbs.len(), 1);
    let limb: &VxlLimb = &vxl.limbs[0];
    assert_eq!(limb.name, "body");
    assert_eq!(limb.size_x, 2);
    assert_eq!(limb.size_y, 2);
    assert_eq!(limb.size_z, 2);
    assert_eq!(limb.normals_mode, 4);
    assert!((limb.scale - 1.0).abs() < f32::EPSILON);
}

#[test]
fn header_limb_number_selects_independent_tailer_array() {
    let vxl = VxlFile::from_bytes(&make_test_vxl_with_nonidentity_tailer())
        .expect("header 0 should select tailer 1 even when the counts differ");
    assert_eq!(vxl.limbs.len(), 1);
    assert!((vxl.limbs[0].scale - 2.5).abs() < f32::EPSILON);
    assert_eq!(vxl.limbs[0].normals_mode, 2);
    assert_eq!(vxl.limbs[0].voxels.len(), 3);
}

#[test]
fn rejects_header_limb_number_outside_tailer_array() {
    let mut data = make_test_vxl_with_nonidentity_tailer();
    let section_header_start = VXL_FILE_HEADER_SIZE + VXL_PALETTE_PAGE_SIZE;
    data[section_header_start + 16..section_header_start + 20].copy_from_slice(&2u32.to_le_bytes());

    let err = VxlFile::from_bytes(&data).expect_err("tailer index 2 is out of range");
    assert!(
        err.to_string()
            .contains("Limb header 0 selects tailer 2, but tailer_count is 2"),
        "unexpected error: {err}"
    );
}

#[test]
fn test_voxel_span_decode() {
    let vxl: VxlFile = VxlFile::from_bytes(&minimal_test_vxl()).expect("Should parse");
    let limb: &VxlLimb = &vxl.limbs[0];
    assert_eq!(limb.voxels.len(), 3);

    assert_eq!(limb.voxels[0].x, 0);
    assert_eq!(limb.voxels[0].y, 0);
    assert_eq!(limb.voxels[0].z, 0);
    assert_eq!(limb.voxels[0].color_index, 10);
    assert_eq!(limb.voxels[0].normal_index, 20);
    assert_eq!(limb.voxels[1].z, 1);
    assert_eq!(limb.voxels[1].color_index, 11);
    assert_eq!(limb.voxels[2].x, 1);
    assert_eq!(limb.voxels[2].y, 1);
    assert_eq!(limb.voxels[2].z, 1);
    assert_eq!(limb.voxels[2].color_index, 50);
}

#[test]
fn test_reject_bad_magic() {
    let mut data: Vec<u8> = minimal_test_vxl();
    data[0] = b'X';
    assert!(VxlFile::from_bytes(&data).is_err());
}

/// Verify the parser handles palette_count != 1 correctly. The original
/// engine supports a variable-length palette section (palette_count × 770
/// bytes); a hard-coded 802-byte assumption breaks for any value other than 1.
#[test]
fn test_variable_palette_count() {
    let data: Vec<u8> = make_test_vxl_with_palette_count(2);
    let vxl: VxlFile = VxlFile::from_bytes(&data).expect("Should parse 2-page palette VXL");
    assert_eq!(vxl.limb_count, 1);
    // Palette is read from the first page, so 256 RGB entries are still produced.
    assert_eq!(vxl.palette.len(), 256);
    // Sections must land after both palette pages.
    let limb: &VxlLimb = &vxl.limbs[0];
    assert_eq!(limb.size_x, 2);
    assert_eq!(limb.size_y, 2);
    assert_eq!(limb.size_z, 2);
}

/// Build a VXL with N palette pages instead of 1 to exercise the
/// variable-length palette section. Same single-limb body as `make_test_vxl`.
fn make_test_vxl_with_palette_count(palette_count: u32) -> Vec<u8> {
    let mut data: Vec<u8> = Vec::new();

    data.extend_from_slice(b"Voxel Animation\0");
    data.extend_from_slice(&palette_count.to_le_bytes());
    data.extend_from_slice(&1u32.to_le_bytes()); // limb_count
    data.extend_from_slice(&1u32.to_le_bytes()); // tailer_count
    let body_size_offset: usize = data.len();
    data.extend_from_slice(&0u32.to_le_bytes()); // body_size (patch later)

    // Variable palette section: palette_count × 770 bytes.
    for page in 0..palette_count {
        data.push(0); // prefix byte
        // Use a different fill per page to detect mis-indexing.
        let fill: u8 = (page + 1) as u8 * 32;
        data.extend_from_slice(&[fill; 768]);
        data.push(0); // suffix byte
    }

    // Section header (28 bytes).
    data.extend_from_slice(b"body\0\0\0\0\0\0\0\0\0\0\0\0");
    data.extend_from_slice(&[0u8; 12]);

    let body_start: usize = data.len();

    // Span pointer table (4 columns × i32) and one trivial voxel run.
    let span_start_pos: usize = data.len() - body_start;
    data.extend_from_slice(&0i32.to_le_bytes());
    data.extend_from_slice(&(-1i32).to_le_bytes());
    data.extend_from_slice(&(-1i32).to_le_bytes());
    data.extend_from_slice(&7i32.to_le_bytes());
    let span_end_pos: usize = data.len() - body_start;
    data.extend_from_slice(&[0u8; 16]);
    let data_span_pos: usize = data.len() - body_start;
    data.push(0);
    data.push(2);
    data.push(10);
    data.push(20);
    data.push(11);
    data.push(21);
    data.push(2);
    data.push(1);
    data.push(1);
    data.push(50);
    data.push(60);
    data.push(1);

    let body_size: u32 = (data.len() - body_start) as u32;
    let bs: [u8; 4] = body_size.to_le_bytes();
    data[body_size_offset..body_size_offset + 4].copy_from_slice(&bs);

    // Section tailer (92 bytes).
    data.extend_from_slice(&(span_start_pos as u32).to_le_bytes());
    data.extend_from_slice(&(span_end_pos as u32).to_le_bytes());
    data.extend_from_slice(&(data_span_pos as u32).to_le_bytes());
    data.extend_from_slice(&1.0f32.to_le_bytes());
    for k in 0..12 {
        let v: f32 = if k == 0 || k == 4 || k == 8 { 1.0 } else { 0.0 };
        data.extend_from_slice(&v.to_le_bytes());
    }
    for &v in &[0.0f32, 0.0, 0.0, 2.0, 2.0, 2.0] {
        data.extend_from_slice(&v.to_le_bytes());
    }
    data.push(2);
    data.push(2);
    data.push(2);
    data.push(4);
    data
}
#[test]
fn truncated_vxl_reports_format_and_size() {
    let data = minimal_test_vxl();
    let error = VxlFile::from_bytes(&data[..data.len() - 1])
        .unwrap_err()
        .to_string();
    assert!(error.contains("VXL"), "{error}");
}
