// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn test_rle_decode_basic() {
    let data = [6, 0, 0, 1, 5, 3];
    let pixels = decode_rle_frame(&data, 3, 1).expect("decode");
    assert_eq!(pixels, vec![0, 5, 3]);
}

#[test]
fn a_huge_header_pixel_count_cannot_reserve_past_the_frame_payload() {
    // 65535x65535 claims 4.3 billion pixels behind four frame bytes; the
    // expansion cap must reject before the capacity reflects the claim.
    let data = [8u8, 0, 0, 0];
    let err = decode_rle_frame(&data, 65535, 65535).expect_err("no payload behind the pixel count");
    let AssetError::ParseError { detail, .. } = err else {
        panic!("expected a SHP parse error: {err:?}");
    };
    assert!(
        detail.contains("cannot produce past"),
        "unexpected detail: {detail}"
    );
}

#[test]
fn truncated_prefix_errors() {
    assert!(decode_rle_frame(&[], 2, 1).is_err());
}

#[test]
fn zero_opcode_without_count_errors() {
    assert!(decode_rle_frame(&[3, 0, 0], 1, 1).is_err());
}

#[test]
fn declared_row_under_run_errors_instead_of_padding() {
    assert!(decode_rle_frame(&[3, 0, 7], 2, 1).is_err());
}

#[test]
fn final_zero_run_overshoot_is_clamped_to_visible_width() {
    let pixels = decode_rle_frame(&[4, 0, 0, 8], 3, 1).expect("overshoot is safe");
    assert_eq!(pixels, vec![0, 0, 0]);
}

#[test]
fn payload_tail_is_ignored_before_the_next_declared_row() {
    let data = [
        6, 0, 9, 8, 0xAA, 0xBB, // row 0: two literals plus ignored tail
        4, 0, 0, 2, // row 1: two transparent pixels
    ];
    let pixels = decode_rle_frame(&data, 2, 2).expect("tail stays inside its row");
    assert_eq!(pixels, vec![9, 8, 0, 0]);
}
