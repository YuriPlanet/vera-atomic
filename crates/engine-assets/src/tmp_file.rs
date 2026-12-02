// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

//! Parser for RA2 .tmp isometric terrain tile files.
//!
//! TMP files define terrain tile templates for RA2's isometric map grid.
//! Each template is a grid of cells containing diamond-shaped tiles (60×30 for RA2).
//! See `tmp_decode` for low-level diamond unpacking and extra-data overlay logic.
//!
//! ## Dependency rules
//! - Part of assets/ — no dependencies on game modules.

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

use crate::error::AssetError;
use crate::pal_file::Palette;
use crate::tmp_decode;
use crate::util::read_helpers::{read_i32_le, read_u32_le};

/// Size of the TMP file header in bytes.
const TMP_HEADER_SIZE: usize = 16;

/// A parsed TMP terrain template containing one or more isometric tiles.
#[derive(Debug)]
pub struct TmpFile {
    pub template_width: u32,
    pub template_height: u32,
    pub tile_width: u32,
    pub tile_height: u32,
    /// Tile cells; None = empty cell in the template grid.
    pub tiles: Vec<Option<TmpTile>>,
}

/// A single tile cell from a TMP file.
///
/// Diamond pixels are unpacked into a rectangular buffer (index 0 = transparent
/// outside the diamond shape).
#[derive(Debug)]
pub struct TmpTile {
    pub height: u8,
    pub terrain_type: u8,
    pub ramp_type: u8,
    pub radar_left: [u8; 3],
    pub radar_right: [u8; 3],
    /// Palette indices, pixel_width × pixel_height. Index 0 is opaque inside
    /// the diamond; zero-filled pixels outside its mask remain transparent.
    pub pixels: Vec<u8>,
    /// Depth buffer, same layout as pixels.
    pub depth: Vec<u8>,
    /// Marks an authored depth plane. An absent plane is decoded as zeros.
    pub has_z_data: bool,
    pub pixel_width: u32,
    pub pixel_height: u32,
    /// Extra-plane Y origin relative to the stored diamond origin. This is
    /// `raw_extra_y - stored_y` when the extra-data flag is set, otherwise 0.
    /// It is distinct from `offset_y`, which is the decoded render bound.
    pub relative_extra_y: i32,
    /// Offset from tile diamond origin (non-zero when extra data extends beyond).
    pub offset_x: i32,
    pub offset_y: i32,
    /// True if tile variants are deterministic damaged states (bridges), not random
    /// visual diversity picks. From HasDamagedData flag (bit 2) in TileCellHeader.
    pub has_damaged_data: bool,
}

impl TmpFile {
    /// Read terrain and slope bytes for each populated subtile without image decoding.
    pub fn terrain_headers_from_bytes(data: &[u8]) -> Result<Vec<Option<(u8, u8)>>, AssetError> {
        let invalid = || AssetError::InvalidTmpFile {
            reason: "Invalid TMP terrain header or offset table".to_owned(),
        };
        let width = read_u32_le(data, 0).ok_or_else(invalid)?;
        let height = read_u32_le(data, 4).ok_or_else(invalid)?;
        if width == 0 || height == 0 || width > 255 || height > 255 {
            return Err(invalid());
        }
        let count = (width * height) as usize;
        let table = data.get(16..).ok_or_else(invalid)?;
        let offsets = table.as_chunks::<4>().0.get(..count).ok_or_else(invalid)?;
        offsets
            .iter()
            .map(|raw| {
                let offset = u32::from_le_bytes(*raw) as usize;
                if offset == 0 {
                    return Ok(None);
                }
                let header = data
                    .get(offset..)
                    .and_then(|v| v.get(..52))
                    .ok_or_else(invalid)?;
                Ok(Some((header[41], header[42])))
            })
            .collect()
    }
    /// Pristine GetSubtileDimensions heights without decoding image planes.
    /// Native 0x547150 returns header height + stored Y - extra Y when bit 0
    /// is set; sparse slots use header height. Consumers apply subtile modulo
    /// to this type-owned table. No canvas union or extra bottom participates.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn draw_heights_from_bytes(data: &[u8]) -> Result<Vec<i32>, AssetError> {
        Self::pristine_header_fields_from_bytes(data)
            .map(|rows| rows.into_iter().map(|row| row.0).collect())
    }

    /// Native547150 dimensions and5471F0 damaged-data gate share the pristine
    /// subimage table. Read both without decoding color/depth planes.
    pub fn pristine_header_fields_from_bytes(data: &[u8]) -> Result<Vec<(i32, bool)>, AssetError> {
        let invalid = || AssetError::InvalidTmpFile {
            reason: "Invalid TMP header/offset table for native draw dimensions".to_owned(),
        };
        let (Some(width), Some(height), Some(base), Some(table)) = (
            read_u32_le(data, 0),
            read_u32_le(data, 4),
            read_i32_le(data, 12),
            data.get(TMP_HEADER_SIZE..),
        ) else {
            return Err(invalid());
        };
        if width == 0 || height == 0 || width > 255 || height > 255 {
            return Err(invalid());
        }
        let count = (width * height) as usize;
        let offsets = table.as_chunks::<4>().0.get(..count).ok_or_else(invalid)?;
        offsets
            .iter()
            .map(|offset| {
                let offset = u32::from_le_bytes(*offset) as usize;
                if offset == 0 {
                    return Ok((base, false));
                }
                // The cell's whole 52-byte header must be in the file.
                let (Some(stored_y), Some(extra_y), Some(flags), Some(_)) = data
                    .get(offset..)
                    .map(|cell| {
                        (
                            read_i32_le(cell, 4),
                            read_i32_le(cell, 24),
                            read_u32_le(cell, 36),
                            cell.get(..52),
                        )
                    })
                    .ok_or_else(invalid)?
                else {
                    return Err(invalid());
                };
                let height = if flags & 1 == 0 {
                    base
                } else {
                    base.wrapping_add(stored_y).wrapping_sub(extra_y)
                };
                Ok((height, flags & 4 != 0))
            })
            .collect()
    }

    /// Parse a TMP file from raw bytes.
    pub fn from_bytes(data: &[u8]) -> Result<Self, AssetError> {
        Self::from_bytes_bounded(data, usize::MAX)
    }

    /// Decode with a shared pixel budget across all populated subtiles.
    pub fn from_bytes_bounded(data: &[u8], max_pixels: usize) -> Result<Self, AssetError> {
        Self::decode(data, None, max_pixels)
    }

    /// Decode only the requested subtiles. Other entries are treated as absent.
    pub fn from_bytes_subtiles(
        data: &[u8],
        subtiles: &[usize],
        max_pixels: usize,
    ) -> Result<Self, AssetError> {
        Self::decode(data, Some(subtiles), max_pixels)
    }

    fn decode(
        data: &[u8],
        selection: Option<&[usize]>,
        max_pixels: usize,
    ) -> Result<Self, AssetError> {
        let (
            Some(raw_template_width),
            Some(raw_template_height),
            Some(tile_width),
            Some(tile_height),
            Some(offset_table),
        ) = (
            read_u32_le(data, 0),
            read_u32_le(data, 4),
            read_u32_le(data, 8),
            read_u32_le(data, 12),
            data.get(TMP_HEADER_SIZE..),
        )
        else {
            return Err(AssetError::InvalidTmpFile {
                reason: format!(
                    "File too small for header: {} bytes (need {})",
                    data.len(),
                    TMP_HEADER_SIZE
                ),
            });
        };

        // The active loader stores only the low byte of each template dimension.
        // Its initial relocation loop still uses the raw dword product, so files
        // whose high bytes change that count have no single safe decoded shape.
        let template_width: u32 = raw_template_width & 0xff;
        let template_height: u32 = raw_template_height & 0xff;
        let raw_cell_count: u64 = u64::from(raw_template_width) * u64::from(raw_template_height);
        let decoded_cell_count: u64 = u64::from(template_width) * u64::from(template_height);
        if raw_cell_count != decoded_cell_count {
            return Err(AssetError::InvalidTmpFile {
                reason: format!(
                    "Raw template cell count {} disagrees with low-byte count {} (raw dimensions {}x{}, decoded {}x{})",
                    raw_cell_count,
                    decoded_cell_count,
                    raw_template_width,
                    raw_template_height,
                    template_width,
                    template_height
                ),
            });
        }
        if raw_template_width & !0xff != 0 || raw_template_height & !0xff != 0 {
            return Err(AssetError::InvalidTmpFile {
                reason: format!(
                    "Template dimensions contain nonzero high bytes: {}x{}",
                    raw_template_width, raw_template_height
                ),
            });
        }
        if template_width == 0 || template_height == 0 {
            return Err(AssetError::InvalidTmpFile {
                reason: format!(
                    "Template dimensions are zero: {}x{}",
                    template_width, template_height
                ),
            });
        }
        if tile_width < tmp_decode::DIAMOND_INITIAL_WIDTH || tile_height < 2 {
            return Err(AssetError::InvalidTmpFile {
                reason: format!(
                    "Tile dimensions too small: {}x{} (min {}x2)",
                    tile_width,
                    tile_height,
                    tmp_decode::DIAMOND_INITIAL_WIDTH
                ),
            });
        }

        let cell_count: usize = decoded_cell_count as usize;
        let Some(offsets) = offset_table.as_chunks::<4>().0.get(..cell_count) else {
            return Err(AssetError::InvalidTmpFile {
                reason: format!(
                    "File too small for offset table: {} bytes (need {} for {} cells)",
                    data.len(),
                    TMP_HEADER_SIZE + cell_count * 4,
                    cell_count
                ),
            });
        };

        let decoded_slots = if let Some(selection) = selection {
            match selection.iter().copied().max() {
                Some(index) if index < cell_count => index + 1,
                Some(index) => {
                    return Err(AssetError::TmpTileOutOfRange {
                        index,
                        count: cell_count,
                    });
                }
                None => 0,
            }
        } else {
            cell_count
        };
        let mut tiles = Vec::with_capacity(decoded_slots);
        tiles.resize_with(decoded_slots, || None);
        let mut remaining = max_pixels;
        let mut decode_slot = |index: usize| -> Result<(), AssetError> {
            let offset = u32::from_le_bytes(offsets[index]);
            if offset != 0 && tiles[index].is_none() {
                tiles[index] = Some(tmp_decode::parse_tile_cell(
                    data,
                    offset as usize,
                    tile_width,
                    tile_height,
                    &mut remaining,
                )?);
            }
            Ok(())
        };
        if let Some(selection) = selection {
            for &index in selection {
                decode_slot(index)?;
            }
        } else {
            for index in 0..decoded_slots {
                decode_slot(index)?;
            }
        }

        Ok(TmpFile {
            template_width,
            template_height,
            tile_width,
            tile_height,
            tiles,
        })
    }

    /// Convert a tile's palette-indexed pixels to RGBA.
    ///
    /// Pixels outside the diamond shape use palette index 0 → transparent (alpha=0).
    /// Pixels INSIDE the diamond that happen to have palette index 0 are rendered
    /// as opaque — index 0 is a valid color within the diamond (often dark/black).
    /// Without this distinction, diamond-border index-0 pixels become transparent
    /// holes showing the black clear color, producing visible dark grid lines
    /// at every isometric cell boundary.
    pub fn tile_to_rgba(
        &self,
        tile_index: usize,
        palette: &Palette,
    ) -> Result<Vec<u8>, AssetError> {
        let cell_count: usize = (self.template_width * self.template_height) as usize;
        if tile_index >= cell_count {
            return Err(AssetError::TmpTileOutOfRange {
                index: tile_index,
                count: cell_count,
            });
        }
        let tile: &TmpTile = self
            .tiles
            .get(tile_index)
            .and_then(Option::as_ref)
            .ok_or_else(|| AssetError::InvalidTmpFile {
                reason: format!("Tile {} is an empty cell", tile_index),
            })?;

        let pixel_count: usize = tile.pixel_width as usize * tile.pixel_height as usize;
        let mut rgba: Vec<u8> = Vec::with_capacity(pixel_count * 4);
        for (i, &idx) in tile.pixels.iter().enumerate() {
            let color = palette.color(idx);
            rgba.push(color.r);
            rgba.push(color.g);
            rgba.push(color.b);
            // Inside the diamond, palette index 0 is a valid color — render opaque.
            // Outside the diamond, index 0 means transparent background. Every
            // other index is opaque: no palette entry is a colour key
            // (ConvertClass 0x0048E740 -> 0x004BBB00 and LightConvertClass
            // 0x00556090 convert every entry by its colour).
            //
            // The index-0 decision must NOT consult the palette's alpha: retail
            // palettes carry no alpha at all — in gamemd, transparency is the
            // BLITTER skipping index 0, never a palette property. The loaders
            // match the retail bytes (index 0 opaque), so gating this on
            // `color.a == 0` silently turned every out-of-diamond corner into
            // an opaque palette-0 (blue) triangle on every tile of every map.
            if idx == 0 {
                let inside = is_inside_diamond(
                    (i as u32) % tile.pixel_width,
                    (i as u32) / tile.pixel_width,
                    self.tile_width,
                    self.tile_height,
                    tile.offset_x,
                    tile.offset_y,
                );
                rgba.push(if inside { 255 } else { 0 });
            } else {
                rgba.push(255);
            }
        }
        Ok(rgba)
    }
}

/// Compute the diamond row width at row `j` for a tile of given height.
///
/// The diamond expands by DIAMOND_WIDTH_STEP each row from the top, reaching
/// full tile_width at the midpoint, then shrinks symmetrically. The last row
/// (j = tile_height - 1) has width 0.
fn diamond_row_width_at(j: u32, tile_height: u32) -> u32 {
    if j >= tile_height {
        return 0;
    }
    // w(j) = STEP * min(j+1, tile_height-1-j)
    let a: u32 = j + 1;
    let b: u32 = tile_height - 1 - j;
    tmp_decode::DIAMOND_WIDTH_STEP * a.min(b)
}

/// Check if a pixel at buffer position (px, py) is inside the diamond shape.
///
/// Accounts for the tile's offset (non-zero when extra data extends the
/// pixel buffer beyond the diamond region, e.g., cliff tiles).
fn is_inside_diamond(
    px: u32,
    py: u32,
    tile_width: u32,
    tile_height: u32,
    offset_x: i32,
    offset_y: i32,
) -> bool {
    // Convert pixel buffer coords to diamond-local coords.
    let dx: i32 = px as i32 + offset_x;
    let dy: i32 = py as i32 + offset_y;

    if dx < 0 || dy < 0 || dx >= tile_width as i32 || dy >= tile_height as i32 {
        return false;
    }

    let j: u32 = dy as u32;
    let row_width: u32 = diamond_row_width_at(j, tile_height);
    if row_width == 0 {
        return false;
    }

    let x_start: u32 = (tile_width - row_width) / 2;
    let x: u32 = dx as u32;
    x >= x_start && x < x_start + row_width
}

#[cfg(test)]
#[path = "tmp_file_tests.rs"]
mod tests;
