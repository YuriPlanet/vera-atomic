// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Extract the water side of a mixed bank once per atlas. Palette entries
//! shared with open water can animate only on a bank, never on other land.
//! Index zero and transparent TMP padding are neither land nor water.
use engine_render_proto::terrain_art::{SurfaceKind, TerrainArt, TileImage};

/// The low range of the existing R16 texture is reserved for indexed water.
/// Values above the palette store a distance in projected horizontal pixels.
pub(super) const BANK_OFFSET: u16 = 256;

pub(super) fn water_colors(art: &TerrainArt) -> [[bool; 256]; 32] {
    // Exclude incidental shoreline colours on mixed water tiles. A strict
    // majority of sampled open-water tiles must use the entry.
    let mut rows = [[0usize; 256]; 32];
    let mut totals = [0usize; 32];
    for tile in &art.tiles {
        let Some(indices) = &tile.indices else {
            continue;
        };
        if indices.kind != SurfaceKind::Water {
            continue;
        }
        let mut seen = [false; 256];
        for (&id, pixel) in indices.pixels.iter().zip(tile.rgba.as_chunks::<4>().0) {
            if pixel[3] != 0 {
                seen[usize::from(id)] = true;
            }
        }
        if seen.iter().any(|&present| present) {
            let row = indices.palette_row as usize;
            totals[row] += 1;
            let counts = &mut rows[row];
            for (count, present) in counts.iter_mut().zip(seen) {
                *count += usize::from(present);
            }
        }
    }
    std::array::from_fn(|i| rows[i].map(|n| n > totals[i] / 2))
}

pub(super) fn encode(tile: &TileImage, water: &[bool; 256], scratch: &mut Vec<u16>) {
    scratch.clear();
    let Some(indices) = &tile.indices else { return };
    if indices.kind == SurfaceKind::Water {
        scratch.extend(indices.pixels.iter().map(|&index| u16::from(index) + 1));
        return;
    }
    // Two passes of a weighted distance transform. Pixels outside the TMP
    // diamond must not create a bright outline along the four tile seams.
    const UNREACHED: u16 = u16::MAX;
    let stride = tile.width as usize;
    scratch.extend(
        indices
            .pixels
            .iter()
            .zip(tile.rgba.as_chunks::<4>().0)
            .map(|(&i, pixel)| {
                if pixel[3] == 0 || water[usize::from(i)] {
                    UNREACHED
                } else {
                    0
                }
            }),
    );
    let wet = |i: usize| tile.rgba[i * 4 + 3] != 0;
    for i in 0..scratch.len() {
        if !wet(i) {
            continue;
        }
        if i % stride != 0 {
            scratch[i] = scratch[i].min(scratch[i - 1].saturating_add(1));
        }
        if i >= stride {
            scratch[i] = scratch[i].min(scratch[i - stride].saturating_add(2));
        }
    }
    for i in (0..scratch.len()).rev() {
        if !wet(i) {
            continue;
        }
        if (i + 1) % stride != 0 {
            scratch[i] = scratch[i].min(scratch[i + 1].saturating_add(1));
        }
        if i + stride < scratch.len() {
            scratch[i] = scratch[i].min(scratch[i + stride].saturating_add(2));
        }
    }
    for d in scratch {
        *d = match *d {
            0 | UNREACHED => 0,
            x => BANK_OFFSET + x,
        };
    }
}
