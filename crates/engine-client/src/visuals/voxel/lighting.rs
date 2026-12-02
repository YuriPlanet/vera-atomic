// Copyright (c) 2026 VERA Atomic Contributors
// Copyright (c) 2026 Halvor Nikolai Rusten and VERA20K contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Flat unit lighting pages, adapted from VERA20K's native execution vectors.
//!
//! From VERA20K commit `2b49b6823e1c627791533f2c183bc63c14ee5458`, using
//! `tools/voxel_oracle/lighting.json` at https://github.com/YuriPlanet/vera20k.
//! To rebuild, sort `cases` by `(step, mode)` and concatenate the decoded
//! hexadecimal `pages` of each case. The 16,384 bytes map normal indices to
//! lighting pages across 32 flat facings and modes 2 and 4. Unwritten normal
//! indices are zero initialized, with ambient page 16 at indices 253..=255.
//! Atomic adapts the facing convention and reads its VPL and palette at runtime.
//! VERA20K's GPL section-7 origin and name terms apply.

const PAGES: &[u8; 32 * 2 * 256] = include_bytes!("flat-lighting-pages.bin");

/// Atomic zero is map +X, eight steps past the native VXL facing zero.
pub(super) fn page(normals_mode: u8, facing: u16, normal: u8) -> u8 {
    let step = (usize::from(super::facing_index(facing)) + 8) & 31;
    let mode = usize::from(normals_mode != 2);
    PAGES[(step * 2 + mode) * 256 + usize::from(normal)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_native_pages_track_facing_mode_and_ambient_tail() {
        assert_eq!(
            [
                page(4, 0, 0),
                page(4, 16384, 0),
                page(4, 32768, 0),
                page(4, 49152, 0)
            ],
            [11, 10, 0, 0]
        );
        assert_eq!(
            [
                page(2, 0, 0),
                page(2, 16384, 0),
                page(2, 32768, 0),
                page(2, 49152, 0)
            ],
            [3, 15, 4, 0]
        );
        for mode in [2, 4] {
            for normal in [253, 254, 255] {
                assert_eq!(page(mode, 8192, normal), 16);
            }
        }
        assert_eq!(page(4, 0, 245), 0);
        assert_eq!(page(2, 0, 36), 0);
    }
}
