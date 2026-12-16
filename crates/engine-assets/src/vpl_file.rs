// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded reader for VPL palette-index lighting tables.
//!
//! The 16-byte header contains the first and last remap indices, the number of
//! sections, and a reserved word. A 768-byte palette follows, then one table
//! of 256 output indices per section. The renderer supplies its own palette;
//! this reader therefore retains only the lookup tables.

use crate::AssetError;
use std::sync::Arc;

const HEADER_AND_PALETTE: usize = 16 + 768;
const SECTION_BYTES: usize = 256;
/// Maximum sections accepted by this reader, bounding retained table storage.
pub const MAX_VPL_SECTIONS: usize = 256;
/// Largest accepted input, including header and the embedded palette.
pub const MAX_VPL_BYTES: usize = HEADER_AND_PALETTE + MAX_VPL_SECTIONS * SECTION_BYTES;

/// Validated lookup tables, cheaply shared by clones without retaining an archive.
#[derive(Clone, Debug)]
pub struct VplFile {
    sections: Arc<[u8]>,
}

impl VplFile {
    /// Decode an input with 1 to 256 sections. Trailing bytes are accepted only
    /// within [`MAX_VPL_BYTES`]; they are not retained.
    pub fn from_bytes(data: &[u8]) -> Result<Self, AssetError> {
        let malformed = |detail: &str| AssetError::ParseError {
            format: "VPL".into(),
            detail: detail.into(),
        };
        if data.len() < HEADER_AND_PALETTE {
            return Err(malformed("truncated header or embedded palette"));
        }
        if data.len() > MAX_VPL_BYTES {
            return Err(malformed("input exceeds the VPL byte limit"));
        }
        let count = u32::from_le_bytes([data[8], data[9], data[10], data[11]]) as usize;
        if !(1..=MAX_VPL_SECTIONS).contains(&count) {
            return Err(malformed("section count is outside 1..=256"));
        }
        let end = HEADER_AND_PALETTE + count * SECTION_BYTES;
        let Some(sections) = data.get(HEADER_AND_PALETTE..end) else {
            return Err(malformed("truncated section tables"));
        };
        Ok(Self {
            sections: Arc::from(sections),
        })
    }

    pub fn section_count(&self) -> usize {
        self.sections.len() / SECTION_BYTES
    }

    /// Contiguous, validated 256-byte rows for a shared device upload.
    /// Cloning a file preserves the identity of this immutable allocation.
    pub fn tables(&self) -> &Arc<[u8]> {
        &self.sections
    }

    /// Return the mapped palette index; an invalid section is not clamped.
    pub fn lookup(&self, section: usize, index: u8) -> Option<u8> {
        if section >= self.section_count() {
            return None;
        }
        self.sections
            .get(section * SECTION_BYTES + usize::from(index))
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(count: usize) -> Vec<u8> {
        let mut bytes = vec![0; HEADER_AND_PALETTE + count * SECTION_BYTES];
        bytes[0..4].copy_from_slice(&16_u32.to_le_bytes());
        bytes[4..8].copy_from_slice(&31_u32.to_le_bytes());
        bytes[8..12].copy_from_slice(&(count as u32).to_le_bytes());
        for section in 0..count {
            for index in 0..SECTION_BYTES {
                bytes[HEADER_AND_PALETTE + section * SECTION_BYTES + index] =
                    (index as u8).wrapping_add(section as u8);
            }
        }
        bytes
    }

    #[test]
    fn decodes_index_tables_and_shares_storage() {
        let parsed = VplFile::from_bytes(&fixture(32)).unwrap();
        assert_eq!(parsed.section_count(), 32);
        assert_eq!(parsed.lookup(0, 255), Some(255));
        assert_eq!(parsed.lookup(31, 250), Some(25));
        assert_eq!(parsed.lookup(32, 0), None);
        assert_eq!(parsed.lookup(usize::MAX, 0), None);
        let clone = parsed.clone();
        assert!(Arc::ptr_eq(parsed.tables(), clone.tables()));
        assert_eq!(parsed.tables()[31 * 256 + 250], 25);
    }

    #[test]
    fn rejects_truncation_and_unbounded_counts() {
        let complete = fixture(2);
        for len in 0..complete.len() {
            assert!(
                VplFile::from_bytes(&complete[..len]).is_err(),
                "length {len}"
            );
        }
        for count in [0_u32, 257, u32::MAX] {
            let mut bad = complete.clone();
            bad[8..12].copy_from_slice(&count.to_le_bytes());
            assert!(VplFile::from_bytes(&bad).is_err());
        }
        let max = fixture(MAX_VPL_SECTIONS);
        assert_eq!(max.len(), MAX_VPL_BYTES);
        assert_eq!(VplFile::from_bytes(&max).unwrap().section_count(), 256);
        let mut oversized = max;
        oversized.push(0);
        assert!(VplFile::from_bytes(&oversized).is_err());
    }

    #[test]
    fn ignores_bounded_trailing_bytes_without_retaining_them() {
        let mut bytes = fixture(1);
        bytes.extend_from_slice(&[0xaa, 0xbb]);
        let parsed = VplFile::from_bytes(&bytes).unwrap();
        assert_eq!(parsed.sections.len(), SECTION_BYTES);
        assert_eq!(parsed.lookup(0, 12), Some(12));
    }
}
