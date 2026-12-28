// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Application-decoded, map-lifetime artwork; no asset paths or decoders.
/// Palette cycling and shoreline motion have different receivers. A bank
/// may contain both wet and dry pixels, and must never rotate as open water.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceKind {
    Water,
    Bank,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceIndices {
    /// Row of 256 RGBA entries shared by this tile family.
    pub palette_row: u8,
    pub kind: SurfaceKind,
    pub pixels: Vec<u8>,
}

/// The application supplies both the authored type (for picking and poses)
/// and NW, NE, SE, SW samples in half-levels for the projected lighting mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileRamp {
    pub kind: u8,
    pub half_levels: [u8; 4],
}

impl TileImage {
    pub fn ramp_id(&self) -> Option<u8> {
        self.ramp.map(|s| s.kind)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TileImage {
    /// Optional original palette index per pixel, used only for presentation.
    pub indices: Option<SurfaceIndices>,
    /// Decoded TMP slope when available.
    pub ramp: Option<TileRamp>,
    pub width: u32,
    pub height: u32,
    /// Image origin relative to the upper-left of the 60x30 tile diamond.
    pub offset_x: i32,
    pub offset_y: i32,
    /// Straight-alpha row-major RGBA8.
    pub rgba: Vec<u8>,
    /// TMP Z bytes, same dimensions as colour. The cell-centre depth is 15;
    /// larger values are farther away. An absent plane uses a flat-row fallback.
    pub depth: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerrainArt {
    /// Deduplicated RGBA8 rows, 1024 bytes each. Indexed surfaces select a row.
    pub palette: Option<Vec<u8>>,
    pub tiles: Vec<TileImage>,
    /// Index into `tiles` for each corresponding TerrainPacket cell.
    pub cells: Vec<u32>,
}
