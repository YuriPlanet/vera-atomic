// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn synthetic_mix_indexes_and_truncation() {
    for new_format in [false, true] {
        let mut bytes = Vec::new();
        if new_format {
            bytes.extend_from_slice(&[0, 0, 0, 0]);
        }
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&crate::mix_hash::mix_hash("TEST.DAT").to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(b"abc");
        let archive = MixArchive::from_bytes(bytes.clone()).unwrap();
        assert_eq!(archive.entry_count(), 1);
        assert_eq!(archive.get_by_name("test.dat"), Some(&b"abc"[..]));
        archive.validate_complete_layout(|_| false).unwrap();
        bytes.truncate(if new_format { 12 } else { 8 });
        assert!(
            MixArchive::from_bytes(bytes)
                .err()
                .unwrap()
                .to_string()
                .contains("index")
        );
    }
    let error = MixArchive::from_bytes(vec![0, 0, 2, 0])
        .err()
        .unwrap()
        .to_string();
    assert!(
        error.contains("decrypt") || error.contains("small"),
        "{error}"
    );
}
