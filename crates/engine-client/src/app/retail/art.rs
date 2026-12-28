// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve the visual plane while the application still owns the map's asset stack.

use super::{err, need};
use engine_assets::{ArchiveSource, pal_file::Palette, tmp_file::TmpFile};
use engine_map::{CellCoord, MapError, retail::LoadedMap};
use engine_render_proto::terrain_art::{SurfaceIndices, SurfaceKind, TerrainArt, TileImage};
use std::collections::BTreeMap;

const MAX_TMP_BYTES: usize = 16 * 1024 * 1024;
const MAX_TMP_PIXELS: usize = 4 * 1024 * 1024;
const MAX_TERRAIN_PIXELS: usize = 4096 * 4096;
type TerrainWithRadar = (TerrainArt, Vec<[[u8; 3]; 2]>);

/// Sample each art tile once, while the map sampler is still available.
pub(crate) fn tile_ramp(kind: u8) -> engine_render_proto::terrain_art::TileRamp {
    let one = 1_i64 << 32;
    let half_levels = [(0, 0), (one, 0), (one, one), (0, one)]
        .map(|(x, y)| engine_map::sample_ramp(0, kind, x, y, 2).map_or(0, |s| s.height as u8));
    engine_render_proto::terrain_art::TileRamp { kind, half_levels }
}

fn surface_kind(code: u8) -> Option<SurfaceKind> {
    match code {
        9 => Some(SurfaceKind::Water),
        10 => Some(SurfaceKind::Bank),
        _ => None,
    }
}

fn surface_indices(terrain_type: u8, pixels: &[u8], palette_row: u8) -> Option<SurfaceIndices> {
    Some(SurfaceIndices {
        palette_row,
        kind: surface_kind(terrain_type)?,
        pixels: pixels.to_vec(),
    })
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
    let mut rows = BTreeMap::new();
    let mut palettes = Vec::<Palette>::new();
    let mut colors = Vec::new();
    let mut materials: Vec<_> = visuals.cells.iter().collect();
    materials.sort_unstable_by_key(|cell| (cell.tile_index, cell.subtile, cell.coord));
    materials.dedup_by_key(|cell| (cell.tile_index, cell.subtile));

    let mut indices = BTreeMap::new();
    let mut tiles = Vec::with_capacity(materials.len());
    let mut radar = Vec::with_capacity(materials.len());
    let mut remaining = MAX_TERRAIN_PIXELS;
    let mut families = Vec::new();
    for group in materials.chunk_by(|left, right| left.tile_index == right.tile_index) {
        let first = group[0];
        let family = visuals
            .theater
            .material(first.tile_index as usize)
            .ok_or_else(|| at_cell("materials", first.coord, "unresolved tile"))?;
        let name = family.image.clone();
        let palette_name = &family.palette;
        let row = if let Some(&id) = rows.get(palette_name) {
            id
        } else {
            let bytes = need(sources, palette_name, 768)
                .map_err(|e| at_cell(palette_name, first.coord, e.reason))?;
            let p = Palette::from_bytes(&bytes)
                .map_err(|e| at_cell(palette_name, first.coord, e.to_string()))?;
            let data: Vec<_> = p
                .colors()
                .iter()
                .flat_map(|c| [c.r, c.g, c.b, 255])
                .collect();
            let id = if let Some(id) = colors
                .as_chunks::<1024>()
                .0
                .iter()
                .position(|row| row.as_slice() == data)
            {
                id as u8
            } else {
                if palettes.len() >= 32 {
                    return Err(at_cell(
                        palette_name,
                        first.coord,
                        "terrain palette row limit (32)",
                    ));
                }
                let id = palettes.len() as u8;
                palettes.push(p);
                colors.extend(data);
                id
            };
            rows.insert(palette_name.clone(), id);
            id
        };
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
            remaining = remaining
                .checked_sub(image.pixels.len())
                .ok_or_else(|| at_cell(&name, cell.coord, "terrain image budget exhausted"))?;
            let (tile, colors) = material(&tmp, &palettes[row as usize], row, &name, cell)?;
            indices.insert((cell.tile_index, cell.subtile), tiles.len() as u32);
            radar.push(colors);
            tiles.push(tile);
        }
        if family.variants && !tmp.tiles.iter().flatten().any(|tile| tile.has_damaged_data) {
            families.push((name, row, group, [tmp.template_width, tmp.template_height]));
        }
    }

    // Reserve every required image first. Optional variants may never displace
    // a pristine tile or change its terrain, elevation or ramp classification.
    let mut variants = BTreeMap::new();
    for (name, row, group, dimensions) in families {
        let Some((stem, ext)) = name.rsplit_once('.') else {
            continue;
        };
        let requested: Vec<_> = group.iter().map(|cell| usize::from(cell.subtile)).collect();
        let mut starts = Vec::new();
        for suffix in 'a'..='z' {
            let sibling = format!("{stem}{suffix}.{ext}");
            let Ok(Some(bytes)) = sources.read(&sibling, MAX_TMP_BYTES) else {
                break;
            };
            let Ok(tmp) =
                TmpFile::from_bytes_subtiles(&bytes, &requested, remaining.min(MAX_TMP_PIXELS))
            else {
                break;
            };
            if [tmp.template_width, tmp.template_height] != dimensions
                || (tmp.tile_width, tmp.tile_height) != (60, 30)
                || group.iter().any(|cell| {
                    let base = &tiles[indices[&(cell.tile_index, cell.subtile)] as usize];
                    tmp.tiles
                        .get(usize::from(cell.subtile))
                        .and_then(Option::as_ref)
                        .is_none_or(|image| {
                            image.has_damaged_data
                                || image.pixel_width != base.width
                                || image.pixel_height != base.height
                                || image.offset_x != base.offset_x
                                || image.offset_y != base.offset_y
                                || surface_kind(image.terrain_type)
                                    != base.indices.as_ref().map(|samples| samples.kind)
                        })
                })
            {
                break;
            }
            starts.push(tiles.len() as u32);
            for &cell in group {
                let (tile, colors) = material(&tmp, &palettes[row as usize], row, &sibling, cell)?;
                remaining -= tile.rgba.len() / 4;
                radar.push(colors);
                tiles.push(tile);
            }
        }
        if !starts.is_empty() {
            variants.insert(group[0].tile_index, (dimensions[0], starts));
        }
    }

    // The visual descriptor is sorted by coordinate while the terrain packet
    // uses StaticMap's chunk traversal. Match by coordinate before publishing.
    let cells = imported
        .map
        .cells()
        .filter(|(coord, _)| imported.map.is_playable(*coord) == Some(true))
        .map(|(coord, _)| {
            let index = visuals
                .cells
                .binary_search_by_key(&coord, |cell| cell.coord)
                .map_err(|_| at_cell("materials", coord, "map cell has no visual descriptor"))?;
            let cell = &visuals.cells[index];
            let base = indices[&(cell.tile_index, cell.subtile)];
            if let Some((width, starts)) = variants.get(&cell.tile_index) {
                let choice = variant(
                    coord,
                    cell.subtile,
                    *width,
                    visuals
                        .theater
                        .material(cell.tile_index as usize)
                        .unwrap()
                        .seed,
                    starts.len() + 1,
                );
                if choice > 0 {
                    let first = indices.range((cell.tile_index, 0)..).next().unwrap().1;
                    return Ok(starts[choice - 1] + (base - first));
                }
            }
            Ok(base)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((
        TerrainArt {
            cells,
            tiles,
            palette: (!colors.is_empty()).then_some(colors),
        },
        radar,
    ))
}

fn material(
    tmp: &TmpFile,
    palette: &Palette,
    palette_row: u8,
    name: &str,
    cell: &engine_map::retail::TerrainVisualCell,
) -> Result<(TileImage, [[u8; 3]; 2]), MapError> {
    let index = usize::from(cell.subtile);
    let image = tmp.tiles[index].as_ref().expect("checked subtile");

    let rgba = tmp
        .tile_to_rgba(index, palette)
        .map_err(|error| at_cell(name, cell.coord, error.to_string()))?;
    // Without an authored Z plane, use a flat diamond whose depth
    // advances with the projected screen row. Preserve real zeroes.
    let depth = if image.has_z_data {
        image.depth.clone()
    } else {
        (0..image.pixel_height)
            .flat_map(|row| {
                let raw = (30_i64 - i64::from(image.offset_y) - i64::from(row)).clamp(0, 255) as u8;
                std::iter::repeat_n(raw, image.pixel_width as usize)
            })
            .collect()
    };

    Ok((
        TileImage {
            indices: surface_indices(image.terrain_type, &image.pixels, palette_row),
            ramp: cell.ramp.map(tile_ramp),
            width: image.pixel_width,
            height: image.pixel_height,
            offset_x: image.offset_x,
            offset_y: image.offset_y,
            rgba,
            depth,
        },
        [image.radar_left, image.radar_right],
    ))
}

fn variant(coord: CellCoord, subtile: u8, width: u32, tile: u32, count: usize) -> usize {
    // All parts of one multi-cell template use the same origin. Avoid consuming
    // simulation RNG or depending on traversal order, viewport and frame time.
    let sub = u32::from(subtile);
    let x = (coord.x as u32).wrapping_sub(sub % width);
    let y = (coord.y as u32).wrapping_sub(sub / width);
    let mut z =
        ((u64::from(x) << 32) | u64::from(y)) ^ u64::from(tile).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) % count as u64) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_template_uses_one_variant_and_neighbours_vary() {
        let mut seen = [false; 6];
        for x in -40..40 {
            let choice = variant(CellCoord { x, y: -2 }, 0, 3, 12, 6);
            seen[choice] = true;
            assert_eq!(choice, variant(CellCoord { x: x + 2, y: -1 }, 5, 3, 12, 6));
        }
        assert!(seen.into_iter().all(|v| v));
    }

    #[test]
    fn only_water_headers_retain_cycling_indices() {
        let identical_source = [240, 246];
        for (code, kind) in [(9, SurfaceKind::Water), (10, SurfaceKind::Bank)] {
            let surface = surface_indices(code, &identical_source, 0).unwrap();
            assert_eq!(surface.kind, kind);
            assert_eq!(surface.pixels, identical_source);
        }
        assert!(surface_indices(0, &identical_source, 0).is_none());
    }
}
