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
/// Maximum input accepted by the CSF reader and its file adapters.
pub const MAX_CSF_BYTES: usize = 16 * 1024 * 1024;
const MAX_LABELS: u32 = 131_072;
const LABEL_HEADER_SIZE: usize = 12;
const VALUE_HEADER_SIZE: usize = 8;

/// Parsed CSF string table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsfFile {
    pub version: u32,
    pub language: u32,
    entries: LookupMap<String, CsfText>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct CsfText {
    value: String,
    raw: String,
    stored_key: String,
}
impl CsfFile {
    /// Parse a CSF file from raw bytes.
    pub fn from_bytes(data: &[u8]) -> Result<Self, AssetError> {
        if data.len() > MAX_CSF_BYTES {
            return Err(parse_error("file exceeds the CSF byte limit"));
        }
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

        let body = data.len() - MIN_FILE_SIZE;
        if label_count > MAX_LABELS
            || (label_count == 0 && string_count != 0)
            || (label_count as usize)
                .saturating_mul(LABEL_HEADER_SIZE)
                .saturating_add((string_count as usize).saturating_mul(VALUE_HEADER_SIZE))
                > body
        {
            return Err(parse_error(
                "header counts do not fit the CSF body or label limit",
            ));
        }
        // Version 2+ stores the language DWORD at +0x14; older tables force
        // language 0.
        let language = if version >= 2 { stored_language } else { 0 };

        // Grow only after a complete record. A bad suffix rejects the table so
        // a caller can keep its previous translations during reload.
        let mut entries = LookupMap::default();
        let mut offset = MIN_FILE_SIZE;
        let mut remaining_strings = string_count;
        for index in 0..label_count {
            let (key, value, count, next_offset) =
                parse_label_entry(data, offset, remaining_strings).ok_or_else(|| {
                    parse_error(format!(
                        "invalid or truncated label {} at byte {offset}",
                        index + 1
                    ))
                })?;
            entries.insert(key, value);
            remaining_strings -= count;
            offset = next_offset;
        }
        if remaining_strings != 0 || offset != data.len() {
            return Err(parse_error(
                "header counts do not account for the entire CSF body",
            ));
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

fn parse_error(detail: impl Into<String>) -> AssetError {
    AssetError::ParseError {
        format: "CSF".into(),
        detail: detail.into(),
    }
}

/// Parse one label entry, with its pair count and verified ending offset.
fn parse_label_entry(
    data: &[u8],
    offset: usize,
    remaining_strings: u32,
) -> Option<(String, CsfText, u32, usize)> {
    let (label_name, pair_count, mut pos) = parse_label_header(data, offset)?;
    if pair_count > remaining_strings
        || pair_count as usize > (data.len() - pos) / VALUE_HEADER_SIZE
    {
        return None;
    }
    let mut value = String::new();
    let mut raw = String::new();
    for _ in 0..pair_count {
        let (encoded, next) = parse_value(data, pos)?;
        let (text, original) = decode_csf_string(encoded)?;
        if value.is_empty() {
            value = text;
            raw = original;
        }
        pos = next;
    }
    let key = label_name.to_ascii_uppercase();
    let entry = CsfText {
        value,
        raw,
        stored_key: label_name,
    };
    Some((key, entry, pair_count, pos))
}

fn parse_label_header(data: &[u8], offset: usize) -> Option<(String, u32, usize)> {
    // 12 bytes, 4 (LBL magic) + 4 (pair count) + 4 (name length), then the
    // name. A header or name the buffer does not hold is an error.
    let rest = data.get(offset..)?;
    if read_u32_le(rest, 0)? != LABEL_MAGIC {
        return None;
    }
    let pair_count = read_u32_le(rest, 4)?;
    let name_len = read_u32_le(rest, 8)? as usize;
    let name = rest.get(LABEL_HEADER_SIZE..)?.get(..name_len)?;
    if name.is_empty() || name.contains(&0) {
        return None;
    }
    let label_name = crate::util::native_string::widen_bytes(name);
    Some((
        label_name,
        pair_count,
        offset + LABEL_HEADER_SIZE + name_len,
    ))
}

fn parse_value(data: &[u8], pos: usize) -> Option<(&[u8], usize)> {
    let rest = data.get(pos..)?;
    let str_magic = read_u32_le(rest, 0)?;
    let has_extra = str_magic == STRING_EXTRA_MAGIC;
    if str_magic != STRING_MAGIC && !has_extra {
        return None;
    }

    // UTF-16-LE: 2 bytes per code unit.
    let byte_count = (read_u32_le(rest, 4)? as usize).checked_mul(2)?;
    let text = rest.get(VALUE_HEADER_SIZE..)?.get(..byte_count)?;
    let mut next = pos + VALUE_HEADER_SIZE + byte_count;

    // Consume the auxiliary value (e.g. a voiceover label) with bounds checks.
    if has_extra {
        let extra_len = read_u32_le(data, next)? as usize;
        next = next.checked_add(4)?.checked_add(extra_len)?;
        if next > data.len() {
            return None;
        }
    }
    Some((text, next))
}

/// Decode a CSF-encoded string: bitwise-NOT each byte, interpret as UTF-16-LE,
/// then apply the engine's load-time whitespace normalization.
fn decode_csf_string(encoded: &[u8]) -> Option<(String, String)> {
    let u16_values: Vec<u16> = encoded
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[lo, hi]| u16::from_le_bytes([!lo, !hi]))
        .collect();
    let raw = String::from_utf16(&u16_values).ok()?;
    let text = String::from_utf16(&normalize_whitespace(&u16_values)).ok()?;
    Some((text, raw))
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
