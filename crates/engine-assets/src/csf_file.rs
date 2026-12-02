// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

//! Read a CSF string table from supplied bytes. Adapted from VERA20K.
use crate::error::AssetError;
use crate::util::lookup_hash::LookupMap;
use crate::util::native_string::with_ascii_uppercase;
use crate::util::read_helpers::read_u32_le;
/// Magic bytes for the file header: " FSC".
const HEADER_MAGIC: u32 = 0x4353_4620;
/// Magic bytes for a label entry: " LBL" in Westwood byte order.
const LABEL_MAGIC: u32 = 0x4C42_4C20;
/// Magic bytes for a regular string value: " RTS" in Westwood byte order.
const STRING_MAGIC: u32 = 0x5354_5220;
/// Magic bytes for a string value with extra data: "WRTS".
const STRING_EXTRA_MAGIC: u32 = 0x5354_5257;
/// Minimum file size: 24-byte header.
const MIN_FILE_SIZE: usize = 24;

/// Parsed CSF string table.
#[derive(Debug, Clone)]
pub struct CsfFile {
    pub version: u32,
    pub language: u32,
    entries: LookupMap<String, CsfText>,
}
#[derive(Debug, Clone)]
struct CsfText {
    value: String,
    raw: String,
    stored_key: String,
}
impl CsfFile {
    /// Parse a CSF file from raw bytes.
    pub fn from_bytes(data: &[u8]) -> Result<Self, AssetError> {
        // +0x10 is reserved.
        let (
            Some(magic),
            Some(version),
            Some(label_count),
            Some(string_count),
            Some(stored_language),
        ) = (
            read_u32_le(data, 0),
            read_u32_le(data, 4),
            read_u32_le(data, 8),
            read_u32_le(data, 12),
            read_u32_le(data, 20),
        )
        else {
            return Err(AssetError::ParseError {
                format: "CSF".to_string(),
                detail: format!(
                    "file too small: {} bytes (minimum {})",
                    data.len(),
                    MIN_FILE_SIZE
                ),
            });
        };

        if magic != HEADER_MAGIC {
            return Err(AssetError::ParseError {
                format: "CSF".to_string(),
                detail: format!(
                    "bad header magic: {:#010X} (expected {:#010X})",
                    magic, HEADER_MAGIC
                ),
            });
        }

        if label_count == 0 || string_count == 0 {
            return Err(AssetError::ParseError {
                format: "CSF".to_string(),
                detail: "header label and string counts must both be nonzero".to_string(),
            });
        }
        // Version 2+ stores the language DWORD at +0x14; older tables force
        // language 0.
        let language = if version >= 2 { stored_language } else { 0 };

        // The header counts are validated but are not the loop bound: retail
        // walks records until the next read/magic check fails. Bound the map
        // reservation by what the buffer could hold — one entry needs at least
        // its 12-byte label header plus a 10-byte one-character string value —
        // so a malformed count cannot steer the allocation before any record
        // is parsed.
        let possible_entries = (data.len() / 22) as u32;
        let mut entries = LookupMap::with_capacity_and_hasher(
            label_count.min(possible_entries) as usize,
            Default::default(),
        );
        let mut offset: usize = 24;

        // Retail walks records until the next read/magic check fails;
        // header counts are validated but are not the loop bound.
        while let Ok((key, value, next_offset)) = parse_label_entry(data, offset) {
            entries.insert(key, value);
            offset = next_offset;
        }

        Ok(Self {
            version,
            language,
            entries,
        })
    }

    /// Look up a label, case-insensitively.
    pub fn get(&self, key: &str) -> Option<&str> {
        with_ascii_uppercase(key, |key| self.entries.get(key).map(|v| v.value.as_str()))
    }
    /// Original label spelling and unnormalized text.
    pub fn raw_entry(&self, key: &str) -> Option<(&str, &str)> {
        with_ascii_uppercase(key, |key| {
            self.entries
                .get(key)
                .map(|v| (v.stored_key.as_str(), v.raw.as_str()))
        })
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries
            .iter()
            .map(|(k, v)| (k.as_str(), v.value.as_str()))
    }
}
/// Parse one label entry starting at `offset`. Returns (key, value, next_offset).
fn parse_label_entry(data: &[u8], offset: usize) -> Result<(String, CsfText, usize), ()> {
    let (label_name, pair_count, mut pos) = parse_label_header(data, offset)?;
    let mut value = CsfText {
        value: String::new(),
        raw: String::new(),
        stored_key: label_name.clone(),
    };
    for _ in 0..pair_count {
        let (parsed, next) = parse_value(data, pos, &label_name)?;
        if value.value.is_empty() {
            value = parsed;
        }
        pos = next;
    }
    Ok((label_name.to_ascii_uppercase(), value, pos))
}

/// One header/value decoder serves base tables and in-place Ares overrides.
fn parse_label_header(data: &[u8], offset: usize) -> Result<(String, u32, usize), ()> {
    // 12 bytes, 4 (LBL magic) + 4 (pair count) + 4 (name length), then the
    // name. A header or name the buffer does not hold is an error.
    let header = || {
        let rest = data.get(offset..)?;
        if read_u32_le(rest, 0)? != LABEL_MAGIC {
            return None;
        }
        let pair_count: u32 = read_u32_le(rest, 4)?;
        let name_len = read_u32_le(rest, 8)? as usize;
        let name = rest.get(12..)?.get(..name_len)?;
        let label_name = crate::util::native_string::widen_bytes(name);
        Some((label_name, pair_count, offset + 12 + name_len))
    };
    header().ok_or(())
}

fn parse_value(data: &[u8], pos: usize, stored_key: &str) -> Result<(CsfText, usize), ()> {
    let value = || {
        let rest = data.get(pos..)?;
        let str_magic: u32 = read_u32_le(rest, 0)?;
        let has_extra = str_magic == STRING_EXTRA_MAGIC;
        if str_magic != STRING_MAGIC && str_magic != STRING_EXTRA_MAGIC {
            return None;
        }

        // UTF-16-LE: 2 bytes per char.
        let byte_count = (read_u32_le(rest, 4)? as usize).checked_mul(2)?;
        let text = rest.get(8..)?.get(..byte_count)?;
        let mut next = pos + 8 + byte_count;

        // Skip the extra value if present (used for audio cue names, not display text).
        if has_extra {
            let extra_len = read_u32_le(data, next)? as usize;
            next = next.checked_add(4)?.checked_add(extra_len)?;
            if next > data.len() {
                return None;
            }
        }
        Some((decode_csf_string(text, stored_key), next))
    };
    value().ok_or(())
}

/// Decode a CSF-encoded string: bitwise-NOT each byte, interpret as UTF-16-LE,
/// then apply the engine's load-time whitespace normalization.
fn decode_csf_string(encoded: &[u8], stored_key: &str) -> CsfText {
    let decoded_bytes: Vec<u8> = encoded.iter().map(|b| !b).collect();
    let u16_values: Vec<u16> = decoded_bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    CsfText {
        value: String::from_utf16_lossy(&normalize_whitespace(&u16_values)),
        raw: String::from_utf16_lossy(&u16_values),
        stored_key: stored_key.to_owned(),
    }
}

/// The original engine normalizes whitespace in every CSF string at load
/// time; retail files rely on it (213 retail strings — briefings, tooltips —
/// carry padding spaces around line breaks that the game never displays).
/// Rules, applied over UTF-16 code units:
/// - a space is dropped when it follows another space, starts the string, or
///   starts a line (i.e. follows a newline/tab);
/// - a space immediately before a newline or tab is dropped;
/// - one trailing space is trimmed.
fn normalize_whitespace(units: &[u16]) -> Vec<u16> {
    const SPACE: u16 = 0x20;
    const NEWLINE: u16 = 0x0A;
    const TAB: u16 = 0x09;
    let mut out: Vec<u16> = Vec::with_capacity(units.len());
    let mut prev: u16 = 0;
    let mut at_line_start = true;
    for &c in units {
        if c == SPACE {
            if prev != SPACE && !at_line_start {
                out.push(c);
                at_line_start = false;
                prev = c;
            }
            // Skipped spaces leave prev/at_line_start untouched.
        } else if c == NEWLINE || c == TAB {
            if prev == SPACE {
                out.pop();
            }
            out.push(c);
            at_line_start = true;
            prev = c;
        } else {
            out.push(c);
            at_line_start = false;
            prev = c;
        }
    }
    if prev == SPACE {
        out.pop();
    }
    out
}

/// Encode a string into CSF format (UTF-16-LE then bitwise-NOT).
#[cfg(any(test, feature = "test-support"))]
fn encode_csf_string(s: &str) -> Vec<u8> {
    let utf16: Vec<u16> = s.encode_utf16().collect();
    utf16
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .map(|b| !b)
        .collect()
}

/// Build a minimal CSF file with one label entry.
#[cfg(any(test, feature = "test-support"))]
fn build_test_csf(label: &str, value: &str) -> Vec<u8> {
    let encoded_value: Vec<u8> = encode_csf_string(value);
    let char_count: u32 = value.encode_utf16().count() as u32;

    let mut data: Vec<u8> = Vec::new();

    // Header (24 bytes).
    data.extend_from_slice(&HEADER_MAGIC.to_le_bytes()); // " FSC"
    data.extend_from_slice(&3u32.to_le_bytes()); // version
    data.extend_from_slice(&1u32.to_le_bytes()); // label count
    data.extend_from_slice(&1u32.to_le_bytes()); // string pair count
    data.extend_from_slice(&0xAABB_CCDDu32.to_le_bytes()); // reserved
    data.extend_from_slice(&0u32.to_le_bytes()); // language (US English)

    // Label entry.
    data.extend_from_slice(&LABEL_MAGIC.to_le_bytes()); // " LBL"
    data.extend_from_slice(&1u32.to_le_bytes()); // 1 string pair
    data.extend_from_slice(&(label.len() as u32).to_le_bytes());
    data.extend_from_slice(label.as_bytes());

    // String value.
    data.extend_from_slice(&STRING_MAGIC.to_le_bytes()); // " RTS"
    data.extend_from_slice(&char_count.to_le_bytes());
    data.extend_from_slice(&encoded_value);

    data
}

#[cfg(test)]
#[path = "csf_file_tests.rs"]
mod tests;
