// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

use crate::tmp_decode::{DIAMOND_INITIAL_WIDTH, DIAMOND_WIDTH_STEP};

/// Compute total diamond pixel count for the given tile height.
fn diamond_pixel_count(tile_height: u32) -> usize {
    let mut total: usize = 0;
    let mut w: u32 = DIAMOND_INITIAL_WIDTH;
    let half_minus_one: u32 = tile_height / 2 - 1;
    for j in 0..tile_height {
        total += w as usize;
        if j < half_minus_one {
            w += DIAMOND_WIDTH_STEP;
        } else {
            w = w.saturating_sub(DIAMOND_WIDTH_STEP);
        }
    }
    total
}

/// Build a minimal valid TMP file: 1×1 template, 8×4 tile.
/// Diamond rows for 8×4: widths 4, 8, 4, 0 → 16 pixels total.
fn make_test_tmp() -> Vec<u8> {
    let (tw, th): (u32, u32) = (8, 4);
    let dpixels: usize = diamond_pixel_count(th);
    let mut data: Vec<u8> = Vec::new();
    // File header (16 bytes).
    data.extend_from_slice(&1u32.to_le_bytes());
    data.extend_from_slice(&1u32.to_le_bytes());
    data.extend_from_slice(&tw.to_le_bytes());
    data.extend_from_slice(&th.to_le_bytes());
    // Offset table: 1 entry.
    data.extend_from_slice(&((TMP_HEADER_SIZE + 4) as u32).to_le_bytes());
    // Tile header (52 bytes).
    data.extend_from_slice(&[0u8; 20]); // bytes 0-19: metadata
    data.extend_from_slice(&0i32.to_le_bytes()); // extra_x
    data.extend_from_slice(&0i32.to_le_bytes()); // extra_y
    data.extend_from_slice(&0u32.to_le_bytes()); // extra_width
    data.extend_from_slice(&0u32.to_le_bytes()); // extra_height
    data.extend_from_slice(&0u32.to_le_bytes()); // flags (no extra)
    data.push(5);
    data.push(1);
    data.push(0); // height, terrain, ramp
    data.extend_from_slice(&[100, 120, 80]); // radar_left
    data.extend_from_slice(&[90, 110, 70]); // radar_right
    data.extend_from_slice(&[0u8; 3]); // padding
    // Diamond pixel data: distinct values 1..=N.
    for i in 0..dpixels {
        data.push((i as u8) + 1);
    }
    data.extend_from_slice(&vec![0u8; dpixels]); // depth
    data
}

#[test]
fn distinguishes_an_absent_depth_plane_from_authored_zero_depth() {
    let mut data = make_test_tmp();
    let absent = TmpFile::from_bytes(&data).unwrap();
    assert!(!absent.tiles[0].as_ref().unwrap().has_z_data);
    let flags = TMP_HEADER_SIZE + 4 + 36;
    data[flags..flags + 4].copy_from_slice(&2u32.to_le_bytes());
    let present = TmpFile::from_bytes(&data).unwrap();
    let present = present.tiles[0].as_ref().unwrap();
    assert!(present.has_z_data);
    assert_eq!(present.depth, absent.tiles[0].as_ref().unwrap().depth);
}

#[test]
fn decoded_pixel_budget_counts_each_populated_subtile() {
    let mut data = make_test_tmp();
    data[0..4].copy_from_slice(&2u32.to_le_bytes());
    // Both slots point at the same source bytes, but occupy two decoded planes.
    data.splice(
        TMP_HEADER_SIZE..TMP_HEADER_SIZE + 4,
        [24u32, 24].map(u32::to_le_bytes).concat(),
    );
    assert!(
        matches!(TmpFile::from_bytes_bounded(&data, 63), Err(AssetError::InvalidTmpFile { reason }) if reason.contains("template pixel budget"))
    );
    assert_eq!(
        TmpFile::from_bytes_bounded(&data, 64).unwrap().tiles.len(),
        2
    );
    let subset = TmpFile::from_bytes_subtiles(&data, &[0, 0], 32).unwrap();
    assert_eq!(subset.tiles.len(), 1);
    assert!(subset.tiles[0].is_some());
    let palette = Palette::from_bytes(&[0; 768]).unwrap();
    assert!(subset.tile_to_rgba(1, &palette).is_err());
    assert!(matches!(
        TmpFile::from_bytes_subtiles(&data, &[2], 64),
        Err(AssetError::TmpTileOutOfRange { index: 2, count: 2 })
    ));
}

/// Header-only file: present cells have no image planes at all.
fn draw_height_headers(slots: &[Option<(i32, i32)>]) -> Vec<u8> {
    let mut data = vec![0; TMP_HEADER_SIZE + slots.len() * 4];
    data[0..4].copy_from_slice(&(slots.len() as u32).to_le_bytes());
    data[4..8].copy_from_slice(&1u32.to_le_bytes());
    data[8..12].copy_from_slice(&60u32.to_le_bytes());
    data[12..16].copy_from_slice(&30u32.to_le_bytes());
    for (index, slot) in slots.iter().enumerate() {
        let Some((stored_y, extra_y)) = slot else {
            continue;
        };
        let offset = data.len();
        let entry = TMP_HEADER_SIZE + index * 4;
        data[entry..entry + 4].copy_from_slice(&(offset as u32).to_le_bytes());
        data.resize(offset + 52, 0);
        data[offset + 4..offset + 8].copy_from_slice(&stored_y.to_le_bytes());
        data[offset + 24..offset + 28].copy_from_slice(&extra_y.to_le_bytes());
        data[offset + 36..offset + 40].copy_from_slice(&1u32.to_le_bytes());
    }
    data
}

#[test]
fn native_draw_heights_read_sparse_slots_and_36_37_without_image_planes() {
    let mut data = draw_height_headers(&[Some((100, 94)), None, Some((100, 93))]);
    assert_eq!(
        TmpFile::draw_heights_from_bytes(&data).unwrap(),
        [36, 30, 37]
    );
    assert!(TmpFile::from_bytes(&data).is_err(), "fixture has no pixels");

    // HasExtraData is the gate, independently of stored origins and all
    // the other flags. A no-extra cell uses the file's diamond height.
    let offset = read_u32_le(&data, TMP_HEADER_SIZE).unwrap() as usize;
    data[offset + 36..offset + 40].copy_from_slice(&6u32.to_le_bytes());
    assert_eq!(
        TmpFile::draw_heights_from_bytes(&data).unwrap(),
        [30, 30, 37]
    );
}

#[test]
fn native_draw_height_uses_stored_origin_not_extra_bottom_or_decoded_union() {
    for (stored_y, extra_y, native_height) in [(100, 94, 36), (100, 93, 37), (-20, -27, 37)] {
        let mut data = draw_height_headers(&[Some((stored_y, extra_y))]);
        let offset = read_u32_le(&data, TMP_HEADER_SIZE).unwrap() as usize;
        let diamond_bytes = diamond_pixel_count(30);
        data[offset + 8..offset + 12].copy_from_slice(&((52 + diamond_bytes) as u32).to_le_bytes());
        data[offset + 28..offset + 32].copy_from_slice(&1u32.to_le_bytes());
        data[offset + 32..offset + 36].copy_from_slice(&80u32.to_le_bytes());
        data.extend(std::iter::repeat_n(1, diamond_bytes));
        data.extend(std::iter::repeat_n(2, 80));

        let decoded = TmpFile::from_bytes(&data).expect("valid diamond and extra planes");
        let tile = decoded.tiles[0].as_ref().unwrap();
        assert_eq!(tile.pixel_height, 80, "the union includes the extra bottom");
        assert_eq!(tile.offset_y, extra_y - stored_y);
        assert_eq!(
            TmpFile::draw_heights_from_bytes(&data).unwrap(),
            [native_height]
        );
    }
}

#[test]
fn native_draw_height_reader_rejects_corrupt_headers_and_cell_offsets() {
    let valid = draw_height_headers(&[Some((0, -7))]);
    let mut corrupt = vec![
        Vec::new(),
        vec![0; 15],
        valid[..19].to_vec(),
        valid[..valid.len() - 1].to_vec(),
    ];
    for (offset, value) in [(0, 0u32), (4, 0), (0, 256), (4, 256), (16, u32::MAX)] {
        let mut data = valid.clone();
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        corrupt.push(data);
    }
    for (index, data) in corrupt.iter().enumerate() {
        assert!(
            TmpFile::draw_heights_from_bytes(data).is_err(),
            "corrupt fixture {index}"
        );
    }
}

/// PIN — out-of-diamond corners are transparent by GEOMETRY, not palette alpha.
///
/// The rectangular tile buffer is index-0 filler outside the isometric
/// diamond. gamemd never draws it (the blitter skips index 0); when this
/// conversion gated the corner test on `color.a == 0`, a byte-faithful
/// (no-alpha) palette turned every corner into an opaque palette-0 (blue)
/// triangle on every tile of every map.
#[test]
fn tile_corners_bake_transparent_even_when_palette_has_no_alpha() {
    let tmp = TmpFile::from_bytes(&make_test_tmp()).expect("parse");
    let pal = Palette::from_bytes(&vec![21u8; 768]).expect("palette");
    assert_eq!(
        pal.color(0).a,
        255,
        "fixture guard: palette carries no alpha"
    );

    let rgba = tmp.tile_to_rgba(0, &pal).expect("convert");
    // 8x4 tile, row 0 diamond width 4 -> columns 0,1 are outside the diamond.
    assert_eq!(rgba[3], 0, "corner (0,0) must be transparent");
    assert_eq!(rgba[7], 0, "corner (1,0) must be transparent");
    // Row 0 columns 2..6 are inside the diamond (indices 1..): opaque.
    assert_eq!(rgba[2 * 4 + 3], 255, "diamond pixel stays opaque");
}

/// Tile pixels inside the diamond draw through the converter entry of
/// their index; ConvertClass (`0x0048E740` -> `0x004BBB00`) and
/// LightConvertClass::UpdateColors (`0x00556090`) key no colour. Retail
/// ISOTEM.PAL stores raw 63,0,63 at index 10.
#[test]
fn a_raw_magenta_palette_entry_inside_the_diamond_draws_opaque() {
    let tmp = TmpFile::from_bytes(&make_test_tmp()).expect("parse");
    let mut pal_data: Vec<u8> = vec![0u8; 768];
    pal_data[3..6].copy_from_slice(&[63, 0, 63]); // index 1, at (2, 0)
    let palette = Palette::from_bytes(&pal_data).expect("palette");

    let rgba = tmp.tile_to_rgba(0, &palette).expect("convert");

    assert_eq!(&rgba[2 * 4..3 * 4], &[252, 0, 252, 255]);
}

#[test]
fn test_parse_tmp_basic() {
    let tmp: TmpFile = TmpFile::from_bytes(&make_test_tmp()).expect("Should parse");
    assert_eq!(tmp.template_width, 1);
    assert_eq!(tmp.template_height, 1);
    assert_eq!(tmp.tile_width, 8);
    assert_eq!(tmp.tile_height, 4);
    assert_eq!(tmp.tiles.len(), 1);
    let tile: &TmpTile = tmp.tiles[0].as_ref().unwrap();
    assert_eq!(tile.height, 5);
    assert_eq!(tile.terrain_type, 1);
    assert_eq!(tile.pixel_width, 8);
    assert_eq!(tile.pixel_height, 4);
}

#[test]
fn test_tmp_tile_diamond_pixels() {
    let tmp: TmpFile = TmpFile::from_bytes(&make_test_tmp()).expect("Should parse");
    let tile: &TmpTile = tmp.tiles[0].as_ref().unwrap();
    assert_eq!(tile.pixels.len(), 32); // 8×4
    // Row 0: 4 pixels centered → positions 2..6, values 1..4.
    assert_eq!(tile.pixels[2], 1);
    assert_eq!(tile.pixels[5], 4);
    // Row 1: 8 pixels full width, values 5..12.
    assert_eq!(tile.pixels[8], 5);
    assert_eq!(tile.pixels[15], 12);
    // Row 2: 4 pixels centered, values 13..16.
    assert_eq!(tile.pixels[18], 13);
    // Outside diamond = 0.
    assert_eq!(tile.pixels[0], 0);
    assert_eq!(tile.pixels[6], 0);
}

#[test]
fn gsi_02_11_rejects_high_byte_template_count_disagreement() {
    let mut data: Vec<u8> = make_test_tmp();
    // Low-byte width remains 1, while the raw dword width becomes 257.
    // Native's stored dimensions and initial relocation count would disagree.
    data[1] = 1;

    let error: AssetError = TmpFile::from_bytes(&data).unwrap_err();
    assert!(
        error.to_string().contains("disagrees with low-byte count"),
        "unexpected error: {error}"
    );
}

#[test]
fn gsi_02_11_rejects_nonzero_dimension_high_bytes() {
    let mut data: Vec<u8> = vec![0; TMP_HEADER_SIZE];
    data[0..4].copy_from_slice(&256u32.to_le_bytes());
    data[4..8].copy_from_slice(&0u32.to_le_bytes());
    data[8..12].copy_from_slice(&8u32.to_le_bytes());
    data[12..16].copy_from_slice(&4u32.to_le_bytes());

    let error: AssetError = TmpFile::from_bytes(&data).unwrap_err();
    assert!(
        error.to_string().contains("nonzero high bytes"),
        "unexpected error: {error}"
    );
}

#[test]
fn gsi_02_11_preserves_sparse_empty_tile_offset() {
    let (tw, th): (u32, u32) = (8, 4);
    let dpixels: usize = diamond_pixel_count(th);
    let mut data: Vec<u8> = Vec::new();
    // Header: 2×1 template.
    data.extend_from_slice(&2u32.to_le_bytes());
    data.extend_from_slice(&1u32.to_le_bytes());
    data.extend_from_slice(&tw.to_le_bytes());
    data.extend_from_slice(&th.to_le_bytes());
    // Offsets: first valid, second empty (0).
    data.extend_from_slice(&((TMP_HEADER_SIZE + 8) as u32).to_le_bytes());
    data.extend_from_slice(&0u32.to_le_bytes());
    // Tile header + data.
    data.extend_from_slice(&[0u8; 20]);
    data.extend_from_slice(&0i32.to_le_bytes());
    data.extend_from_slice(&0i32.to_le_bytes());
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&[0u8; 3]); // height, terrain, ramp
    data.extend_from_slice(&[0u8; 6]); // radar
    data.extend_from_slice(&[0u8; 3]); // padding
    data.extend_from_slice(&vec![1u8; dpixels]);
    data.extend_from_slice(&vec![0u8; dpixels]);

    let tmp: TmpFile = TmpFile::from_bytes(&data).expect("Should parse");
    assert_eq!(tmp.tiles.len(), 2);
    assert!(tmp.tiles[0].is_some());
    assert!(tmp.tiles[1].is_none());
}

#[test]
fn test_diamond_row_width_at_standard_60x30() {
    // Row 0: width 4 (top tip of diamond).
    assert_eq!(diamond_row_width_at(0, 30), 4);
    // Row 14: width 60 (widest row).
    assert_eq!(diamond_row_width_at(14, 30), 60);
    // Row 15: width 56 (shrinking phase).
    assert_eq!(diamond_row_width_at(15, 30), 56);
    // Row 28: width 4 (bottom tip).
    assert_eq!(diamond_row_width_at(28, 30), 4);
    // Row 29: width 0 (last row, empty).
    assert_eq!(diamond_row_width_at(29, 30), 0);
    // Out of bounds.
    assert_eq!(diamond_row_width_at(30, 30), 0);
}

#[test]
fn gsi_02_11_index_zero_inside_diamond_is_opaque() {
    // Build a TMP where diamond-interior pixels include palette index 0.
    // Verify tile_to_rgba makes those pixels opaque (alpha=255) instead
    // of transparent.
    let (tw, th): (u32, u32) = (8, 4);
    let dpixels: usize = diamond_pixel_count(th);
    let mut data: Vec<u8> = Vec::new();
    data.extend_from_slice(&1u32.to_le_bytes());
    data.extend_from_slice(&1u32.to_le_bytes());
    data.extend_from_slice(&tw.to_le_bytes());
    data.extend_from_slice(&th.to_le_bytes());
    data.extend_from_slice(&((TMP_HEADER_SIZE + 4) as u32).to_le_bytes());
    data.extend_from_slice(&[0u8; 20]);
    data.extend_from_slice(&0i32.to_le_bytes());
    data.extend_from_slice(&0i32.to_le_bytes());
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&0u32.to_le_bytes());
    data.push(0);
    data.push(0);
    data.push(0);
    data.extend_from_slice(&[0u8; 6]);
    data.extend_from_slice(&[0u8; 3]);
    // All diamond pixels are index 0 (palette index 0).
    data.extend_from_slice(&vec![0u8; dpixels]);
    data.extend_from_slice(&vec![0u8; dpixels]);

    let tmp: TmpFile = TmpFile::from_bytes(&data).expect("Should parse");
    // Palette entries are opaque; index 0 is decided by the diamond.
    let palette: Palette = Palette::from_bytes(&vec![0u8; 768]).expect("palette");
    let rgba: Vec<u8> = tmp.tile_to_rgba(0, &palette).expect("Should convert");

    // 8x4 tile. Row 0: 4 pixels at x=2..5 inside diamond.
    // Pixel at (2, 0) = idx 2 in the pixel buffer → RGBA at offset 2*4.
    let inside_alpha: u8 = rgba[2 * 4 + 3];
    assert_eq!(inside_alpha, 255, "index 0 inside diamond should be opaque");

    // Pixel at (0, 0) is outside diamond → should be transparent.
    let outside_alpha: u8 = rgba[3];
    assert_eq!(
        outside_alpha, 0,
        "index 0 outside diamond should be transparent"
    );
}
#[test]
fn truncated_tmp_reports_format_and_size() {
    let data = make_test_tmp();
    let error = TmpFile::from_bytes(&data[..19]).unwrap_err().to_string();
    assert!(error.contains("TMP"), "{error}");
}

#[test]
fn terrain_headers_need_no_image_planes_and_reject_truncation() {
    let mut data = draw_height_headers(&[Some((0, 0)), None]);
    let offset = read_u32_le(&data, TMP_HEADER_SIZE).unwrap() as usize;
    data[offset + 41] = 9;
    data[offset + 42] = 3;
    assert_eq!(
        TmpFile::terrain_headers_from_bytes(&data).unwrap(),
        [Some((9, 3)), None]
    );
    data.truncate(offset + 51);
    assert!(TmpFile::terrain_headers_from_bytes(&data).is_err());
}
