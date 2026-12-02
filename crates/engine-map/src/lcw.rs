// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

// Modified from VERA20K (GPL-3.0-only), commit 2b49b6823e1c627791533f2c183bc63c14ee5458. See NOTICE.md.
//! LCW (Lempel-Castle-Welch) / Format80 decompression.
//!
//! Westwood's proprietary compression used for overlay data in RA2/TS maps.
//! The [OverlayPack] and [OverlayDataPack] sections use LCW compression
//! (different from the LZO used by [IsoMapPack5]).
//!
//! ## Command byte encoding
//! - `0x00-0x7F` (bit7=0): 2-byte relative back-reference copy
//! - `0x80` (count=0): end-of-data marker
//! - `0x80-0xBF` (bit7=1, bit6=0): literal copy from source
//! - `0xC0-0xFD`: 3-byte absolute copy from earlier output
//! - `0xFE`: RLE fill (repeat a byte N times)
//! - `0xFF`: 5-byte large absolute copy from earlier output
//!
//! ## Reference
//! Verified against actual RA2 map data.
//!
//! ## Dependency rules
//! - Part of util/ — no game dependencies.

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

/// Errors during LCW decompression.
#[derive(Debug)]
pub enum LcwError {
    /// Input data ended unexpectedly.
    InputTruncated,
    /// Back-reference points before the start of the output buffer.
    InvalidBackRef { src_index: usize, dest_index: usize },
    /// Output buffer overflow.
    OutputOverflow { needed: usize, capacity: usize },
}

impl std::fmt::Display for LcwError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LcwError::InputTruncated => write!(f, "LCW input data truncated"),
            LcwError::InvalidBackRef {
                src_index,
                dest_index,
            } => {
                write!(
                    f,
                    "LCW invalid back-ref: src={} dest={}",
                    src_index, dest_index
                )
            }
            LcwError::OutputOverflow { needed, capacity } => {
                write!(
                    f,
                    "LCW output overflow: need {} bytes, buffer is {}",
                    needed, capacity
                )
            }
        }
    }
}

impl std::error::Error for LcwError {}

/// Decompress LCW/Format80 data into a pre-sized output buffer.
///
/// Returns the number of bytes written to `dest`.
/// Decompression stops when the end marker (0x80) is reached or input is exhausted.
pub fn lcw_decompress(src: &[u8], dest: &mut [u8]) -> Result<usize, LcwError> {
    let mut si: usize = 0; // source index
    let mut di: usize = 0; // dest index

    loop {
        if si >= src.len() {
            return Ok(di);
        }
        let cmd: u8 = src[si];
        si += 1;

        if (cmd & 0x80) == 0 {
            // Case 2: Relative back-reference copy (0x00-0x7F).
            // 2-byte command: count from bits 4-6, distance from bits 0-3 + next byte.
            if si >= src.len() {
                return Err(LcwError::InputTruncated);
            }
            let second: u8 = src[si];
            si += 1;

            let count: usize = (((cmd & 0x70) >> 4) + 3) as usize;
            let distance: usize = (((cmd & 0x0F) as usize) << 8) | second as usize;

            if distance == 0 || distance > di {
                return Err(LcwError::InvalidBackRef {
                    src_index: di.wrapping_sub(distance),
                    dest_index: di,
                });
            }
            if di + count > dest.len() {
                return Err(LcwError::OutputOverflow {
                    needed: di + count,
                    capacity: dest.len(),
                });
            }

            replicate_previous(dest, di, di - distance, count);
            di += count;
        } else if (cmd & 0x40) == 0 {
            // Case 1: Literal copy (0x80-0xBF).
            // Lower 6 bits = byte count. Count 0 = end marker.
            let count: usize = (cmd & 0x3F) as usize;
            if count == 0 {
                return Ok(di); // End of data.
            }
            if si + count > src.len() {
                return Err(LcwError::InputTruncated);
            }
            if di + count > dest.len() {
                return Err(LcwError::OutputOverflow {
                    needed: di + count,
                    capacity: dest.len(),
                });
            }
            dest[di..di + count].copy_from_slice(&src[si..si + count]);
            si += count;
            di += count;
        } else {
            // 0xC0-0xFF: extended commands.
            let lower6: u8 = cmd & 0x3F;

            if lower6 == 0x3E {
                // Case 4: RLE fill (cmd == 0xFE).
                // Next 2 bytes = count (u16 LE), then 1 byte = fill value.
                if si + 3 > src.len() {
                    return Err(LcwError::InputTruncated);
                }
                let count: usize = u16::from_le_bytes([src[si], src[si + 1]]) as usize;
                let value: u8 = src[si + 2];
                si += 3;

                if di + count > dest.len() {
                    return Err(LcwError::OutputOverflow {
                        needed: di + count,
                        capacity: dest.len(),
                    });
                }
                dest[di..di + count].fill(value);
                di += count;
            } else if lower6 == 0x3F {
                // Case 5: Large absolute copy (cmd == 0xFF).
                // Next 2 bytes = count (u16 LE), then 2 bytes = absolute source position (u16 LE).
                if si + 4 > src.len() {
                    return Err(LcwError::InputTruncated);
                }
                let count: usize = u16::from_le_bytes([src[si], src[si + 1]]) as usize;
                let abs_pos: usize = u16::from_le_bytes([src[si + 2], src[si + 3]]) as usize;
                si += 4;

                if abs_pos >= di {
                    return Err(LcwError::InvalidBackRef {
                        src_index: abs_pos,
                        dest_index: di,
                    });
                }
                if di + count > dest.len() {
                    return Err(LcwError::OutputOverflow {
                        needed: di + count,
                        capacity: dest.len(),
                    });
                }
                for i in 0..count {
                    dest[di + i] = dest[abs_pos + i];
                }
                di += count;
            } else {
                // Case 3: Short absolute copy (0xC0-0xFD, excluding 0xFE/0xFF).
                // count = lower6 + 3, then 2 bytes = absolute source position (u16 LE).
                let count: usize = lower6 as usize + 3;
                if si + 2 > src.len() {
                    return Err(LcwError::InputTruncated);
                }
                let abs_pos: usize = u16::from_le_bytes([src[si], src[si + 1]]) as usize;
                si += 2;

                if abs_pos >= di {
                    return Err(LcwError::InvalidBackRef {
                        src_index: abs_pos,
                        dest_index: di,
                    });
                }
                if di + count > dest.len() {
                    return Err(LcwError::OutputOverflow {
                        needed: di + count,
                        capacity: dest.len(),
                    });
                }
                for i in 0..count {
                    dest[di + i] = dest[abs_pos + i];
                }
                di += count;
            }
        }
    }
}

/// Copy bytes from earlier in the output buffer, handling overlapping regions.
/// When distance is 1, replicates the previous byte (RLE-like behavior).
fn replicate_previous(dest: &mut [u8], di: usize, src_idx: usize, count: usize) {
    if di - src_idx == 1 {
        // Distance 1: repeat the single previous byte.
        let val: u8 = dest[di - 1];
        dest[di..di + count].fill(val);
    } else {
        // General case: byte-by-byte copy (handles overlapping regions).
        for i in 0..count {
            dest[di + i] = dest[src_idx + i];
        }
    }
}

/// Decompress chunked LCW data (same chunk format as LZO).
///
/// Chunk layout: [u16 LE src_len][u16 LE dst_len][src_len bytes of LCW data]
/// Chunks repeat until all data is consumed. The caller supplies the maximum
/// total decoded size; every advertised chunk is checked before allocation.
pub fn decompress_chunks(data: &[u8], maximum_output: usize) -> Result<Vec<u8>, LcwError> {
    let mut result: Vec<u8> = Vec::new();
    let mut offset: usize = 0;

    while offset + 4 <= data.len() {
        let src_len: usize = u16::from_le_bytes([data[offset], data[offset + 1]]) as usize;
        let dst_len: usize = u16::from_le_bytes([data[offset + 2], data[offset + 3]]) as usize;
        offset += 4;

        if offset + src_len > data.len() {
            return Err(LcwError::InputTruncated);
        }

        let start = result.len();
        let end = start
            .checked_add(dst_len)
            .filter(|&end| end <= maximum_output)
            .ok_or(LcwError::OutputOverflow {
                needed: start.saturating_add(dst_len),
                capacity: maximum_output,
            })?;
        result
            .try_reserve_exact(dst_len)
            .map_err(|_| LcwError::OutputOverflow {
                needed: end,
                capacity: result.capacity(),
            })?;
        result.resize(end, 0);
        let written = lcw_decompress(&data[offset..offset + src_len], &mut result[start..end])?;
        if written != dst_len {
            return Err(LcwError::InputTruncated);
        }
        offset += src_len;
    }

    if offset != data.len() {
        return Err(LcwError::InputTruncated);
    }
    Ok(result)
}
