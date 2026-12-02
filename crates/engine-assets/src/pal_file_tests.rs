// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn gsi_02_13_palette_uses_native_component_shift() {
    let mut data: Vec<u8> = vec![0u8; PAL_FILE_SIZE];
    data[3] = 63;
    data[4] = 31;
    data[5] = 1;

    let pal: Palette = Palette::from_bytes(&data).expect("Should parse valid palette");

    assert_eq!(pal.color(1), Color::rgb(252, 124, 4));
}

/// Every gamemd palette load stores `raw << 2` and nothing else: Init_Game
/// `0x0052BA60` (ANIM, PALETTE, UNITSNO, CAMEO, MOUSEPAL, GRFXTXT),
/// Init_Theater `0x005349C0`, Read_Theater_TileSets_INI (`0x005454DB`) and
/// ConvertClass__BuildFromPaletteFile `0x0072ADE0`. ConvertClass
/// (`0x0048E740` -> `0x004BBB00`) then packs all 256 entries. No entry is
/// keyed: a raw 63,0,63 entry, index 0 included, stays its colour.
#[test]
fn every_entry_decodes_opaque_including_raw_magenta() {
    let mut data: Vec<u8> = vec![0u8; PAL_FILE_SIZE];
    data[..3].copy_from_slice(&[63, 0, 63]);
    data[204 * 3..204 * 3 + 3].copy_from_slice(&[63, 0, 63]);

    let rgba = Palette::from_bytes(&data).expect("parse").to_rgba_bytes();

    assert_eq!(&rgba[..4], &[252, 0, 252, 255]);
    assert_eq!(&rgba[204 * 4..205 * 4], &[252, 0, 252, 255]);
    assert!(rgba.as_chunks::<4>().0.iter().all(|entry| entry[3] == 255));
}

#[test]
fn test_house_color_remap() {
    let data: Vec<u8> = vec![0u8; PAL_FILE_SIZE];
    let pal: Palette = Palette::from_bytes(&data).expect("Should parse");

    // Create red house colors.
    let red_house: [Color; HOUSE_COLOR_COUNT] = [Color::rgb(255, 0, 0); HOUSE_COLOR_COUNT];
    let remapped: Palette = pal.with_house_colors(&red_house);

    // Indices 16–31 should now be red.
    for i in HOUSE_COLOR_START..(HOUSE_COLOR_START + HOUSE_COLOR_COUNT) {
        assert_eq!(remapped.colors()[i], Color::rgb(255, 0, 0));
    }

    // Other indices should be unchanged (still black from the zero input).
    assert_eq!(remapped.color(0), Color::rgb(0, 0, 0));
    assert_eq!(remapped.color(32), Color::rgb(0, 0, 0));
}
#[test]
fn truncated_pal_reports_expected_and_actual() {
    let error = Palette::from_bytes(&[0; 767]).unwrap_err().to_string();
    assert!(error.contains("768") && error.contains("767"), "{error}");
}
