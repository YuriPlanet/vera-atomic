// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// PIN — index 0 is transparent by BLITTER contract, not palette content.
///
/// Retail palettes carry no alpha; the loaders preserve that (index 0
/// opaque in the `Palette`). gamemd's transparent SHP blitters skip
/// index-0 pixels unconditionally, so frame conversion must key on the
/// INDEX. When this keyed on `color.a` instead, every sprite in the game
/// grew an opaque palette-0 (blue) box the moment palette loading went
/// byte-faithful — invisible to the whole suite until a live run.
#[test]
fn frame_to_rgba_bakes_index_zero_transparent_even_when_palette_has_no_alpha() {
    let shp = ShpFile::from_bytes(&make_test_shp_raw()).expect("parse");
    // 768 raw bytes: EVERY entry opaque, index 0 included.
    let pal = Palette::from_bytes(&vec![21u8; 768]).expect("palette");
    assert_eq!(
        pal.color(0).a,
        255,
        "fixture guard: palette carries no alpha"
    );

    // Test frame pixels are [1, 2, 3, 0] — the last one is index 0.
    let rgba = shp.frame_to_rgba(0, &pal).expect("convert");
    assert_eq!(rgba[3], 255, "index 1 stays opaque");
    assert_eq!(rgba[7], 255, "index 2 stays opaque");
    assert_eq!(rgba[11], 255, "index 3 stays opaque");
    assert_eq!(
        rgba[15], 0,
        "index 0 must bake transparent regardless of palette alpha"
    );
}

/// Build a minimal valid SHP file with one uncompressed 2x2 frame.
fn make_test_shp_raw() -> Vec<u8> {
    let mut data: Vec<u8> = Vec::new();

    // File header (8 bytes): zero=0, width=2, height=2, frame_count=1
    data.extend_from_slice(&0u16.to_le_bytes()); // zero
    data.extend_from_slice(&2u16.to_le_bytes()); // width
    data.extend_from_slice(&2u16.to_le_bytes()); // height
    data.extend_from_slice(&1u16.to_le_bytes()); // frame_count

    // Frame header (24 bytes):
    // Byte layout: x(2) y(2) w(2) h(2) format(1) padding(11) data_offset(4)
    let data_offset: u32 = 8 + 24; // right after the header
    data.extend_from_slice(&0u16.to_le_bytes()); // +0: frame_x
    data.extend_from_slice(&0u16.to_le_bytes()); // +2: frame_y
    data.extend_from_slice(&2u16.to_le_bytes()); // +4: frame_width
    data.extend_from_slice(&2u16.to_le_bytes()); // +6: frame_height
    data.push(0x00); // +8: format (0 = raw)
    data.extend_from_slice(&[0u8; 3]); // +9: padding (3 bytes)
    data.extend_from_slice(&[0x40, 0x80, 0xC0]); // +12: radar colour R,G,B
    data.extend_from_slice(&[0u8; 5]); // +15: unused + reserved
    data.extend_from_slice(&data_offset.to_le_bytes()); // +20: data_offset

    // Pixel data: 2x2 = 4 bytes (palette indices: 1, 2, 3, 0)
    data.extend_from_slice(&[1, 2, 3, 0]);

    data
}

fn make_test_shp_with_format(format: u8, payload: &[u8]) -> Vec<u8> {
    let mut data = make_test_shp_raw();
    data[8 + 8] = format;
    data.truncate(8 + 24);
    data.extend_from_slice(payload);
    data
}

#[test]
fn encoded_frame_view_preserves_rle_and_following_file_bytes() {
    let payload = [4, 0, 0, 2, 4, 0, 7, 8, 0xF1, 0x82];
    let data = make_test_shp_with_format(3, &payload);
    assert_eq!(ShpFile::decode_frame(&data, 0).unwrap(), [0, 0, 7, 8]);
    assert_eq!(ShpFile::encoded_frame_data(&data, 0).unwrap(), payload);
    assert!(ShpFile::encoded_frame_data(&data, 1).is_err());
    let mut invalid = data;
    invalid[28..32].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(ShpFile::encoded_frame_data(&invalid, 0).is_err());
}

#[test]
fn frame_count_reader_validates_headers_without_decoding_pixels() {
    let mut data = make_test_shp_raw();
    data.truncate(8 + 24);

    assert_eq!(ShpFile::frame_count_from_bytes(&data).unwrap(), 1);
    assert!(
        ShpFile::from_bytes(&data).is_err(),
        "the full parser must still validate the missing pixel payload"
    );
}

#[test]
fn frame_count_reader_rejects_a_truncated_declared_header_table() {
    let mut data = make_test_shp_raw();
    data[6..8].copy_from_slice(&2u16.to_le_bytes());

    let error = ShpFile::frame_count_from_bytes(&data).unwrap_err();
    assert!(matches!(&error, AssetError::InvalidShpHeader { .. }));
    assert_eq!(
        error.to_string(),
        ShpFile::from_bytes(&data).unwrap_err().to_string(),
        "the cheap reader and full parser must preserve header error semantics"
    );
}

#[test]
fn format_two_and_three_share_the_rle_zero_grammar() {
    let payload = [
        4, 0, 0, 2, // row 0: two transparent pixels
        4, 0, 7, 8, // row 1: two literals
    ];
    let format_two =
        ShpFile::from_bytes(&make_test_shp_with_format(2, &payload)).expect("format 2 row/RLE");
    let format_three =
        ShpFile::from_bytes(&make_test_shp_with_format(3, &payload)).expect("format 3 row/RLE");

    assert_eq!(format_two.frames[0].format, 2);
    assert_eq!(format_three.frames[0].format, 3);
    assert_eq!(format_two.frames[0].pixels, vec![0, 0, 7, 8]);
    assert_eq!(format_two.frames[0].pixels, format_three.frames[0].pixels);
}

#[test]
fn format_dispatch_uses_bit_one_for_extended_rows() {
    let extended_payload = [
        4, 0, 0, 2, // row 0
        4, 0, 5, 6, // row 1
    ];
    let extended = ShpFile::from_bytes(&make_test_shp_with_format(6, &extended_payload))
        .expect("format 6 has bit 1 set");
    assert_eq!(extended.frames[0].pixels, vec![0, 0, 5, 6]);

    let raw = ShpFile::from_bytes(&make_test_shp_with_format(4, &[0, 2, 5, 9]))
        .expect("format 4 has bit 1 clear");
    assert_eq!(raw.frames[0].format, 4);
    assert_eq!(raw.frames[0].pixels, vec![0, 2, 5, 9]);
}

#[test]
fn empty_bitfield_formats_keep_metadata_with_zero_data_offset() {
    for format in [4, 204] {
        let mut data = make_test_shp_raw();
        data[8 + 4..8 + 8].fill(0); // zero frame width and height
        data[8 + 8] = format;
        data[8 + 20..8 + 24].fill(0); // native empty-frame null data
        data.truncate(8 + 24);

        let shp = ShpFile::from_bytes(&data).expect("empty metadata frame");
        let frame = &shp.frames[0];
        assert_eq!(frame.format, format);
        assert_eq!(frame.radar_color, [0x40, 0x80, 0xC0]);
        assert_eq!((frame.frame_width, frame.frame_height), (0, 0));
        assert!(frame.pixels.is_empty());
    }
}

#[test]
fn a_frame_decodes_alone_and_an_index_past_the_last_is_out_of_range() {
    // The raw 2x2 test frame, then a frame whose data starts past the end.
    let one = make_test_shp_raw();
    let mut data = one[..8].to_vec();
    data[6..8].copy_from_slice(&2u16.to_le_bytes());
    let mut first = one[8..32].to_vec();
    first[20..24].copy_from_slice(&56u32.to_le_bytes());
    let mut second = first.clone();
    second[20..24].copy_from_slice(&1000u32.to_le_bytes());
    data.extend(first);
    data.extend(second);
    data.extend_from_slice(&one[32..]);

    assert!(
        ShpFile::from_bytes(&data).is_err(),
        "frame 1 fails the file"
    );
    assert_eq!(ShpFile::decode_frame(&data, 0).unwrap(), vec![1, 2, 3, 0]);
    assert!(matches!(
        ShpFile::decode_frame(&data, 2),
        Err(AssetError::ShpFrameOutOfRange { index: 2, count: 2 })
    ));
}

#[test]
fn nonempty_frame_with_zero_data_offset_errors() {
    let mut data = make_test_shp_raw();
    data[8 + 20..8 + 24].fill(0);
    assert!(ShpFile::from_bytes(&data).is_err());
}

#[test]
fn raw_frame_requires_its_exact_visible_extent_inside_the_file() {
    let mut data = make_test_shp_raw();
    data.pop();
    assert!(ShpFile::from_bytes(&data).is_err());
}

#[test]
fn gsi_02_13_frame_to_rgba_uses_native_shifted_palette_channels() {
    let data: Vec<u8> = make_test_shp_raw();
    let shp: ShpFile = ShpFile::from_bytes(&data).expect("Should parse");

    // Create a palette where index 1 = red, index 2 = green, index 3 = blue
    let mut pal_data: Vec<u8> = vec![0u8; 768];
    pal_data[3] = 63; // Index 1: R=63 (max red)
    pal_data[7] = 63; // Index 2: G=63 (max green)
    pal_data[11] = 63; // Index 3: B=63 (max blue)

    let palette: Palette = Palette::from_bytes(&pal_data).expect("Should parse palette");
    let rgba: Vec<u8> = shp.frame_to_rgba(0, &palette).expect("Should convert");

    // 2x2 * 4 bytes = 16 bytes
    assert_eq!(rgba.len(), 16);
    // Pixel 0 (index 1): native-shifted red (252, 0, 0, 255)
    assert_eq!(rgba[0], 252); // R
    assert_eq!(rgba[1], 0); // G
    assert_eq!(rgba[3], 255); // A (opaque)
    // Pixel 3 (index 0): transparent
    assert_eq!(rgba[15], 0); // A (transparent)
}

/// BlitTransXlat<unsigned short>::BlitForward `0x004912B0` and
/// RLEBlitTransXlat<unsigned short>::Blit `0x004960A0` skip only source
/// index 0 and write the converter entry for every other index; no entry
/// is keyed. A raw 63,0,63 palette entry draws as its colour.
#[test]
fn a_raw_magenta_palette_entry_draws_opaque() {
    let shp = ShpFile::from_bytes(&make_test_shp_raw()).expect("parse");
    let mut pal_data: Vec<u8> = vec![0u8; 768];
    pal_data[6..9].copy_from_slice(&[63, 0, 63]); // index 2, pixel 1
    let palette = Palette::from_bytes(&pal_data).expect("palette");

    let rgba = shp.frame_to_rgba(0, &palette).expect("convert");

    assert_eq!(&rgba[4..8], &[252, 0, 252, 255]);
    assert_eq!(rgba[15], 0, "index 0 stays transparent");
}
#[test]
fn truncated_shp_reports_format() {
    let data = make_test_shp_raw();
    let error = ShpFile::from_bytes(&data[..31]).unwrap_err().to_string();
    assert!(error.contains("SHP"), "{error}");
}
