// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn csf_synthetic_and_truncated_header() {
    let data = build_test_csf("NAME:TEST", "Hello");
    let table = CsfFile::from_bytes(&data).unwrap();
    assert_eq!(table.get("name:test"), Some("Hello"));
    let error = CsfFile::from_bytes(&data[..23]).unwrap_err().to_string();
    assert!(error.contains("CSF") && error.contains("small"), "{error}");
    // Upstream follows retail: an incomplete trailing record is ignored.
    let partial = CsfFile::from_bytes(&data[..data.len() - 1]).unwrap();
    assert_eq!(partial.get("name:test"), None);
}
