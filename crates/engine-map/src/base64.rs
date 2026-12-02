// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

// Modified from VERA20K (GPL-3.0-only), commit 2b49b6823e1c627791533f2c183bc63c14ee5458. See NOTICE.md.
//! Base64 decoder for IsoMapPack5 and other binary sections in RA2 .map files.
//!
//! Standard alphabet (A-Za-z0-9+/), `=` padding. Whitespace and newlines are
//! skipped since map files split base64 data across numbered INI keys.
//!
//! ## Dependency rules
//! - Part of util/ — no dependencies on game modules.

// Outside data reaches this module: it refuses bad input, never panics.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable
    )
)]

/// Decode a base64 string to raw bytes.
///
/// Skips any whitespace/newline characters (map files store base64 data across
/// multiple numbered INI lines). Returns an error if invalid characters are found.
pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    // Build a flat buffer of 6-bit values, skipping whitespace.
    let mut sextet_buf: Vec<u8> = Vec::with_capacity(input.len());
    let mut padding: usize = 0;

    for ch in input.chars() {
        if ch.is_ascii_whitespace() {
            continue;
        }
        if ch == '=' {
            padding += 1;
            continue;
        }
        if padding > 0 {
            return Err("Invalid base64: data after padding".into());
        }
        let val: u8 = decode_char(ch)?;
        sextet_buf.push(val);
    }

    if !(sextet_buf.len() + padding).is_multiple_of(4) {
        return Err(format!(
            "Invalid base64: length {} (+ {} padding) is not a multiple of 4",
            sextet_buf.len(),
            padding
        ));
    }

    if padding > 2 || (padding > 0 && (sextet_buf.len() % 4 + padding != 4)) {
        return Err("Invalid base64 padding".into());
    }

    // Each group of 4 sextets → 3 bytes. Final group may produce 1 or 2 bytes.
    let full_groups: usize = sextet_buf.len() / 4;
    let remainder: usize = sextet_buf.len() % 4;
    let mut output: Vec<u8> = Vec::with_capacity(full_groups * 3 + 2);

    for group in sextet_buf.chunks(4) {
        if group.len() == 4 {
            let combined: u32 = (group[0] as u32) << 18
                | (group[1] as u32) << 12
                | (group[2] as u32) << 6
                | (group[3] as u32);
            output.push((combined >> 16) as u8);
            output.push((combined >> 8) as u8);
            output.push(combined as u8);
        } else if group.len() == 3 {
            // 3 sextets → 2 bytes (1 padding char).
            let combined: u32 =
                (group[0] as u32) << 18 | (group[1] as u32) << 12 | (group[2] as u32) << 6;
            output.push((combined >> 16) as u8);
            output.push((combined >> 8) as u8);
        } else if group.len() == 2 {
            // 2 sextets → 1 byte (2 padding chars).
            let combined: u32 = (group[0] as u32) << 18 | (group[1] as u32) << 12;
            output.push((combined >> 16) as u8);
        }
    }

    // If there was padding, trim the extra bytes from the last full group.
    if remainder == 0 && padding > 0 {
        let trim: usize = output.len().saturating_sub(padding);
        output.truncate(trim);
    }

    Ok(output)
}

/// Decode a single base64 character to its 6-bit value.
fn decode_char(ch: char) -> Result<u8, String> {
    match ch {
        'A'..='Z' => Ok(ch as u8 - b'A'),
        'a'..='z' => Ok(ch as u8 - b'a' + 26),
        '0'..='9' => Ok(ch as u8 - b'0' + 52),
        '+' => Ok(62),
        '/' => Ok(63),
        _ => Err(format!("Invalid base64 character: {:?}", ch)),
    }
}
