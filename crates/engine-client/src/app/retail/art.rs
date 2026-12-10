// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve the visual plane while the application still owns the map's asset stack.

use super::{err, need};
use engine_assets::{ArchiveSource, pal_file::Palette, tmp_file::TmpFile};
use engine_map::{CellCoord, MapError, retail::LoadedMap};
use engine_render_proto::terrain_art::{TerrainArt, TileImage};
use std::collections::BTreeMap;

const MAX_TMP_BYTES: usize = 16 * 1024 * 1024;
const MAX_TMP_PIXELS: usize = 4 * 1024 * 1024;
const MAX_TERRAIN_PIXELS: usize = 4096 * 4096;
type TerrainWithRadar = (TerrainArt, Vec<[[u8; 3]; 2]>);

fn water_indices(terrain_type: u8, pixels: &[u8]) -> Vec<u8> {
    if terrain_type == 9 {
        pixels.to_vec()
    } else {
        Vec::new()
    }
}

fn at_cell(asset: &str, cell: CellCoord, reason: impl Into<String>) -> MapError {
    MapError {
        cell: Some(cell),
        ..err(asset, "terrain art", reason)
    }
}

#[cfg(test)]
pub(super) fn decode_terrain(
    imported: &LoadedMap,
    sources: &impl ArchiveSource,
) -> Result<TerrainArt, MapError> {
    decode_terrain_with_radar(imported, sources).map(|(terrain, _)| terrain)
}

pub(super) fn decode_terrain_with_radar(
    imported: &LoadedMap,
    sources: &impl ArchiveSource,
) -> Result<TerrainWithRadar, MapError> {
    let visuals = &imported.visuals;
    let palette_name = format!("iso{}.pal", visuals.theater.extension());
    let palette = Palette::from_bytes(&need(sources, &palette_name, 768)?)
        .map_err(|error| err(&palette_name, "terrain art", error.to_string()))?;

    let mut materials: Vec<_> = visuals.cells.iter().collect();
    materials.sort_unstable_by_key(|cell| (cell.tile_index, cell.subtile, cell.coord));
    materials.dedup_by_key(|cell| (cell.tile_index, cell.subtile));

    let mut indices = BTreeMap::new();
    let mut tiles = Vec::with_capacity(materials.len());
    let mut radar = Vec::with_capacity(materials.len());
    let mut remaining = MAX_TERRAIN_PIXELS;
    for group in materials.chunk_by(|left, right| left.tile_index == right.tile_index) {
        let first = group[0];
        let name = visuals
            .theater
            .filename(first.tile_index as usize)
            .ok_or_else(|| {
                at_cell(
                    &palette_name,
                    first.coord,
                    format!("tile {} has no TMP name", first.tile_index),
                )
            })?;
        let bytes = need(sources, &name, MAX_TMP_BYTES)
            .map_err(|error| at_cell(&name, first.coord, error.reason))?;
        let requested: Vec<_> = group.iter().map(|cell| usize::from(cell.subtile)).collect();
        let tmp = TmpFile::from_bytes_subtiles(&bytes, &requested, remaining.min(MAX_TMP_PIXELS))
            .map_err(|error| at_cell(&name, first.coord, error.to_string()))?;
        if (tmp.tile_width, tmp.tile_height) != (60, 30) {
            return Err(at_cell(&name, first.coord, "expected a 60×30 base tile"));
        }
        for &cell in group {
            let index = usize::from(cell.subtile);
            let image = tmp
                .tiles
                .get(index)
                .and_then(Option::as_ref)
                .ok_or_else(|| at_cell(&name, cell.coord, format!("missing subtile {index}")))?;
            let pixels = image.pixel_width as usize * image.pixel_height as usize;
            remaining = remaining
                .checked_sub(pixels)
                .ok_or_else(|| at_cell(&name, cell.coord, "terrain image budget exhausted"))?;
            let rgba = tmp
                .tile_to_rgba(index, &palette)
                .map_err(|error| at_cell(&name, cell.coord, error.to_string()))?;
            // Without an authored Z plane, use a flat diamond whose depth
            // advances with the projected screen row. Preserve real zeroes.
            let depth = if image.has_z_data {
                image.depth.clone()
            } else {
                (0..image.pixel_height)
                    .flat_map(|row| {
                        let raw = (30_i64 - i64::from(image.offset_y) - i64::from(row))
                            .clamp(0, 255) as u8;
                        std::iter::repeat_n(raw, image.pixel_width as usize)
                    })
                    .collect()
            };
            indices.insert((cell.tile_index, cell.subtile), tiles.len() as u32);
            radar.push([image.radar_left, image.radar_right]);
            tiles.push(TileImage {
                indices: water_indices(image.terrain_type, &image.pixels),
                ramp: cell.ramp,
                width: image.pixel_width,
                height: image.pixel_height,
                offset_x: image.offset_x,
                offset_y: image.offset_y,
                rgba,
                depth,
            });
        }
    }

    // The visual descriptor is sorted by coordinate while the terrain packet
    // uses StaticMap's chunk traversal. Match by coordinate before publishing.
    let cells = imported
        .map
        .cells()
        .map(|(coord, _)| {
            let index = visuals
                .cells
                .binary_search_by_key(&coord, |cell| cell.coord)
                .map_err(|_| at_cell(&palette_name, coord, "map cell has no visual descriptor"))?;
            let cell = &visuals.cells[index];
            Ok(indices[&(cell.tile_index, cell.subtile)])
        })
        .collect::<Result<Vec<_>, _>>()?;
    let colors = palette
        .colors()
        .iter()
        .flat_map(|c| [c.r, c.g, c.b, 255])
        .collect();
    Ok((
        TerrainArt {
            cells,
            tiles,
            palette: Some(colors),
        },
        radar,
    ))
}

#[cfg(test)]
mod tests {
    use super::water_indices;

    #[test]
    fn only_water_headers_retain_cycling_indices() {
        let identical_source = [240, 246];
        assert_eq!(water_indices(9, &identical_source), identical_source);
        assert!(water_indices(0, &identical_source).is_empty());
    }
}
