// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Application-decoded, map-lifetime artwork; no asset paths or decoders.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TileImage {
    /// Source TMP ramp type, when available for this terrain artwork.
    pub ramp: Option<u8>,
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
    pub tiles: Vec<TileImage>,
    /// Index into `tiles` for each corresponding TerrainPacket cell.
    pub cells: Vec<u32>,
}
