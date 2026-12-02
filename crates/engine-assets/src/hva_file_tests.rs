// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn test_parse_hva_basic() {
    let data: Vec<u8> = minimal_test_hva();
    let hva: HvaFile = HvaFile::from_bytes(&data).expect("Should parse");
    assert_eq!(hva.frame_count, 2);
    assert_eq!(hva.section_count, 1);
    assert_eq!(hva.section_names.len(), 1);
    assert_eq!(hva.section_names[0], "body");
    assert_eq!(hva.transforms.len(), 2);
}

#[test]
fn test_get_transform() {
    let data: Vec<u8> = minimal_test_hva();
    let hva: HvaFile = HvaFile::from_bytes(&data).expect("Should parse");

    // Frame 0: identity (translation = 0,0,0 at indices 3,7,11).
    let m0: &[f32; 12] = hva.get_transform(0, 0).expect("frame 0");
    assert!((m0[0] - 1.0).abs() < f32::EPSILON);
    assert!((m0[3] - 0.0).abs() < f32::EPSILON);
    assert!((m0[7] - 0.0).abs() < f32::EPSILON);
    assert!((m0[11] - 0.0).abs() < f32::EPSILON);

    // Frame 1: translation = (1, 2, 3).
    let m1: &[f32; 12] = hva.get_transform(1, 0).expect("frame 1");
    assert!((m1[3] - 1.0).abs() < f32::EPSILON);
    assert!((m1[7] - 2.0).abs() < f32::EPSILON);
    assert!((m1[11] - 3.0).abs() < f32::EPSILON);

    // Out of range returns None.
    assert!(hva.get_transform(2, 0).is_none());
    assert!(hva.get_transform(0, 1).is_none());
}
#[test]
fn truncated_hva_reports_format_and_size() {
    let data = minimal_test_hva();
    let error = HvaFile::from_bytes(&data[..data.len() - 1])
        .unwrap_err()
        .to_string();
    assert!(error.contains("HVA"), "{error}");
}
