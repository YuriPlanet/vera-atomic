// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// A 52-byte cell header with no pixel payload behind it.
fn header_only_cell(extra: u32) -> Vec<u8> {
    let mut data = vec![0u8; TILE_HEADER_SIZE];
    data[36..40].copy_from_slice(&extra.to_le_bytes());
    data
}

/// An extra image whose origin sits 8000 px away from a 60x30 tile with
/// one extra byte behind it would pass the byte budget and zero two
/// 128 MiB planes; the side cap refuses it first.
#[test]
fn a_far_extra_origin_is_refused_before_its_planes_are_reserved() {
    let mut data = header_only_cell(FLAG_HAS_EXTRA_DATA);
    data[20..24].copy_from_slice(&(-8000i32).to_le_bytes());
    data[24..28].copy_from_slice(&(-8000i32).to_le_bytes());
    data[28..32].copy_from_slice(&1u32.to_le_bytes());
    data[32..36].copy_from_slice(&1u32.to_le_bytes());
    let mut remaining = usize::MAX;
    let err = parse_tile_cell(&data, 0, 60, 30, &mut remaining)
        .expect_err("an extra image thousands of pixels away must not decode");
    let AssetError::InvalidTmpFile { reason } = err else {
        panic!("expected a TMP parse error: {err:?}");
    };
    assert!(reason.contains("a side"), "unexpected reason: {reason}");
}

#[test]
fn oversized_header_dimensions_reject_on_the_budget_not_an_allocation() {
    // 65536x65536 would ask for 8 GiB of zeroed planes; the diamond
    // accumulator must hit the tile budget before any plane is reserved.
    let data = header_only_cell(0);
    let mut remaining = usize::MAX;
    let err = parse_tile_cell(&data, 0, 0x1_0000, 0x1_0000, &mut remaining)
        .expect_err("dimensions without payload must not decode");
    let AssetError::InvalidTmpFile { reason } = err else {
        panic!("expected a TMP parse error: {err:?}");
    };
    assert!(reason.contains("budget"), "unexpected reason: {reason}");
}
