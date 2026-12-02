// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn csf_requires_the_entire_declared_table() {
    let data = build_test_csf("NAME:TEST", "Hello");
    let table = CsfFile::from_bytes(&data).unwrap();
    assert_eq!(table.get("name:test"), Some("Hello"));
    let error = CsfFile::from_bytes(&data[..23]).unwrap_err().to_string();
    assert!(error.contains("CSF") && error.contains("small"), "{error}");
    for end in 24..data.len() {
        assert!(CsfFile::from_bytes(&data[..end]).is_err(), "prefix {end}");
    }
    let mut trailing = data.clone();
    trailing.push(0);
    assert!(CsfFile::from_bytes(&trailing).is_err());
    for field in [8, 12, 28, 32] {
        let mut bad_count = data.clone();
        bad_count[field..field + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(CsfFile::from_bytes(&bad_count).is_err(), "field {field}");
    }
}

#[test]
fn csf_checks_extra_payloads_and_utf16() {
    let label = "NAME:TEST";
    let mut data = build_test_csf(label, "  电厂  🚀  ");
    let value_offset = MIN_FILE_SIZE + LABEL_HEADER_SIZE + label.len();
    data[value_offset..value_offset + 4].copy_from_slice(&STRING_EXTRA_MAGIC.to_le_bytes());
    data.extend_from_slice(&4u32.to_le_bytes());
    data.extend_from_slice(b"VOX1");
    let table = CsfFile::from_bytes(&data).unwrap();
    assert_eq!(table.get("name:test"), Some("电厂 🚀"));
    assert_eq!(table.raw_entry("Name:Test"), Some((label, "  电厂  🚀  ")));

    assert!(CsfFile::from_bytes(&data[..data.len() - 1]).is_err());
    // Replace the final code unit with an unpaired UTF-16 high surrogate.
    let last_code_unit = data.len() - 8 - 2;
    data[last_code_unit..last_code_unit + 2].copy_from_slice(&(!0xd800u16).to_le_bytes());
    assert!(CsfFile::from_bytes(&data).is_err());
}

#[test]
fn csf_long_label_with_many_alternates_retains_first_displayable_value() {
    let label = "LongLabel".repeat(4_096);
    let mut data = build_test_csf(&label, "");
    const EMPTY_ALTERNATES: u32 = 4_096;
    let pair_count = EMPTY_ALTERNATES + 2;
    data[12..16].copy_from_slice(&pair_count.to_le_bytes());
    data[28..32].copy_from_slice(&pair_count.to_le_bytes());
    for _ in 1..EMPTY_ALTERNATES {
        data.extend(STRING_MAGIC.to_le_bytes());
        data.extend(0_u32.to_le_bytes());
    }
    for text in ["  One  ", "Two"] {
        data.extend(STRING_MAGIC.to_le_bytes());
        data.extend((text.encode_utf16().count() as u32).to_le_bytes());
        data.extend(encode_csf_string(text));
    }
    let table = CsfFile::from_bytes(&data).unwrap();
    assert_eq!(table.get(&label), Some("One"));
    assert_eq!(table.raw_entry(&label), Some((label.as_str(), "  One  ")));
    // A malformed alternate still rejects the whole table.
    assert!(CsfFile::from_bytes(&data[..data.len() - 1]).is_err());
}
