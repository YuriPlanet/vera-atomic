// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared bounds, validation and packing for map-lifetime terrain artwork.
mod shore;
use crate::{HALF_HEIGHT, HALF_WIDTH, project_cell};
use engine_render_proto::{
    Cell, TerrainPacket,
    terrain_art::{TerrainArt, TileImage},
};
use std::{error::Error, fmt};

const ATLAS_SIDE: u32 = 4096;
const MAX_TILE_SIDE: u32 = 512;
const MAX_IMAGES: usize = 65_536;
const MAX_ORIGIN: u32 = 8192;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TerrainArtError {
    CellCount { expected: usize, actual: usize },
    TooManyImages,
    InvalidImage { index: usize },
    MissingImage { cell: usize, index: u32 },
    AtlasFull,
}
impl fmt::Display for TerrainArtError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid terrain artwork: {self:?}")
    }
}
impl Error for TerrainArtError {}

pub(crate) fn validate(terrain: &TerrainPacket, art: &TerrainArt) -> Result<(), TerrainArtError> {
    if art.cells.len() != terrain.cells.len() {
        return Err(TerrainArtError::CellCount {
            expected: terrain.cells.len(),
            actual: art.cells.len(),
        });
    }
    if art.tiles.len() > MAX_IMAGES {
        return Err(TerrainArtError::TooManyImages);
    }
    for (index, tile) in art.tiles.iter().enumerate() {
        let bytes = (tile.width as usize)
            .checked_mul(tile.height as usize)
            .and_then(|pixels| pixels.checked_mul(4));
        if tile.width == 0
            || tile.height == 0
            || tile.width > MAX_TILE_SIDE
            || tile.height > MAX_TILE_SIDE
            || tile.offset_x.unsigned_abs() > MAX_ORIGIN
            || tile.offset_y.unsigned_abs() > MAX_ORIGIN
            || bytes != Some(tile.rgba.len())
            || tile.indices.as_ref().is_some_and(|samples| {
                samples.pixels.len() != tile.depth.len()
                    || art.palette.as_ref().is_none_or(|p| {
                        !p.len().is_multiple_of(1024)
                            || p.len() > 32 * 1024
                            || samples.palette_row as usize >= p.len() / 1024
                    })
            })
            || (tile.width as usize).checked_mul(tile.height as usize) != Some(tile.depth.len())
        {
            return Err(TerrainArtError::InvalidImage { index });
        }
    }
    for (cell, &index) in art.cells.iter().enumerate() {
        if art.tiles.get(index as usize).is_none() {
            return Err(TerrainArtError::MissingImage { cell, index });
        }
    }
    Ok(())
}

pub(crate) fn rect(cell: &Cell, tile: &TileImage) -> ([f32; 2], [f32; 2]) {
    let center = project_cell(cell.x, cell.y, cell.height);
    let min = [
        center[0] - HALF_WIDTH + tile.offset_x as f32,
        center[1] - HALF_HEIGHT + tile.offset_y as f32,
    ];
    (
        min,
        [min[0] + tile.width as f32, min[1] + tile.height as f32],
    )
}

pub(crate) fn base_depth(cell: &Cell) -> f32 {
    // The TMP blitter compensates for the elevation in the projected row
    // before applying its per-pixel depth byte. Height still moves the quad.
    crate::sprite::DepthMode::Art.at([cell.x as f32 + 0.5, cell.y as f32 + 0.5, 0.0])
}

pub(crate) fn placeholder_depth(cell: &Cell) -> f32 {
    crate::sprite::DepthMode::Placeholder.at([
        cell.x as f32 + 0.5,
        cell.y as f32 + 0.5,
        f32::from(cell.height) * (13.0 / 32.0),
    ])
}

pub(crate) struct Atlas {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub depth: Vec<u8>,
    pub indices: Vec<u16>,
    pub palette: Vec<u8>,
    pub origins: Vec<[u32; 2]>,
}

/// Shelf pack with one transparent guard pixel surrounding every image.
pub(crate) fn pack(art: &TerrainArt) -> Result<Atlas, TerrainArtError> {
    let mut origins = Vec::with_capacity(art.tiles.len());
    let (mut x, mut y, mut shelf_height) = (0_u32, 0_u32, 0_u32);
    for tile in &art.tiles {
        let width = tile.width + 2;
        let height = tile.height + 2;
        if x + width > ATLAS_SIDE {
            x = 0;
            y += shelf_height;
            shelf_height = 0;
        }
        if y + height > ATLAS_SIDE {
            return Err(TerrainArtError::AtlasFull);
        }
        origins.push([x + 1, y + 1]);
        x += width;
        shelf_height = shelf_height.max(height);
    }
    let height = (y + shelf_height).max(1);
    let mut rgba = vec![0; ATLAS_SIDE as usize * height as usize * 4];
    let mut depth = vec![0; ATLAS_SIDE as usize * height as usize];
    let mut indices = if art.tiles.iter().any(|tile| tile.indices.is_some()) {
        vec![0; ATLAS_SIDE as usize * height as usize]
    } else {
        Vec::new()
    };
    let water = shore::water_colors(art);
    let mut coded = Vec::new();
    for (tile, &[x, y]) in art.tiles.iter().zip(&origins) {
        let row = tile.indices.as_ref().map_or(0, |s| s.palette_row);
        shore::encode(tile, &water[row as usize], &mut coded);
        // Low eleven bits cover indices 1..256 and bank distances up to
        // 512+2*512, leaving five bits for the palette row.
        if row != 0 {
            for code in &mut coded {
                *code |= u16::from(row) << 11;
            }
        }
        let row_bytes = tile.width as usize * 4;
        for row in 0..tile.height as usize {
            let source = row * row_bytes;
            let dest = ((y as usize + row) * ATLAS_SIDE as usize + x as usize) * 4;
            rgba[dest..dest + row_bytes].copy_from_slice(&tile.rgba[source..source + row_bytes]);
            let depth_source = row * tile.width as usize;
            let depth_dest = (y as usize + row) * ATLAS_SIDE as usize + x as usize;
            depth[depth_dest..depth_dest + tile.width as usize]
                .copy_from_slice(&tile.depth[depth_source..depth_source + tile.width as usize]);
            if !coded.is_empty() {
                let n = tile.width as usize;
                indices[depth_dest..depth_dest + n]
                    .copy_from_slice(&coded[depth_source..depth_source + n]);
            }
        }
    }
    Ok(Atlas {
        width: ATLAS_SIDE,
        height,
        rgba,
        depth,
        indices,
        palette: art.palette.clone().unwrap_or_else(|| vec![0; 1024]),
        origins,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shelf_rejects_a_full_atlas_before_allocating_pixels() {
        // Packing rejects before copying; actual image-size validation is separate.
        let tiles = (0..50)
            .map(|_| TileImage {
                indices: None,
                ramp: None,
                width: 512,
                height: 512,
                offset_x: 0,
                offset_y: 0,
                rgba: Vec::new(),
                depth: Vec::new(),
            })
            .collect();
        let art = TerrainArt {
            palette: None,
            tiles,
            cells: Vec::new(),
        };
        assert!(matches!(pack(&art), Err(TerrainArtError::AtlasFull)));
    }
}
