// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Visual-only load-time terrain transitions. Reference: `vera-mod-base/src/map/lat.rs`.
//! The four terrain groups use N/E/S/W masks, followed by two ordered slope
//! passes. This operates after static terrain and its movement edges are built.

use super::TerrainVisualCell;
use crate::{
    CellCoord,
    native::{self, IsoCell, Sections},
    theater::{SubtileHeader, Theater},
};
use engine_assets::ArchiveSource;
use std::collections::{BTreeMap, BTreeSet};

const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// N/E/S/W bits set on exposed borders, shared by native and imported LAT.
pub fn border_mask<T>(neighbors: [T; 4], joins: impl Fn(T) -> bool) -> u32 {
    neighbors.into_iter().enumerate().fold(
        0,
        |mask, (bit, v)| if joins(v) { mask } else { mask | (1 << bit) },
    )
}

#[derive(Clone, Debug)]
struct Group {
    base: u32,
    transition: u32,
    exempt: Vec<(u32, u32)>,
}

impl Group {
    fn contains(&self, tile: u32) -> bool {
        tile == self.base || (self.transition..=self.transition + 15).contains(&tile)
    }

    fn fix(&self, tile: u32, neighbors: [u32; 4]) -> u32 {
        if !self.contains(tile) {
            return tile;
        }
        let mask = border_mask(neighbors, |other| {
            self.contains(other) || self.exempt.iter().any(|&(a, b)| (a..=b).contains(&other))
        });
        if mask == 0 {
            self.base
        } else {
            self.transition + mask
        }
    }
}

#[derive(Default)]
struct Config {
    groups: Vec<Group>,
    ramps: Option<(u32, u32)>,
}

impl Config {
    fn parse(sections: &Sections, theater: &Theater) -> Self {
        let set_range = |key: &str| -> Option<std::ops::Range<usize>> {
            let ordinal = native::value(sections, "general", key)?
                .parse::<usize>()
                .ok()?;
            theater.tile_set(ordinal)
        };
        let set = |key: &str, minimum: u32| -> Option<u32> {
            let range = set_range(key)?;
            (range.len() >= minimum as usize).then_some(range.start as u32)
        };
        let mut groups = Vec::new();
        for (base_key, lat_key, exemptions) in [
            ("roughtile", "roughlat", &[][..]),
            ("sandtile", "sandlat", &[][..]),
            (
                "greentile",
                "greenlat",
                &[("shorepieces", 42), ("waterbridge", 2)][..],
            ),
            (
                "pavetile",
                "pavelat",
                &[("miscpavetile", 14), ("medians", 14), ("pavedroads", 21)][..],
            ),
        ] {
            if let (Some(base), Some(transition)) = (set(base_key, 1), set(lat_key, 16)) {
                let exempt = exemptions
                    .iter()
                    .filter_map(|&(key, len)| {
                        let range = set_range(key)?;
                        if range.is_empty() {
                            return None;
                        }
                        let end = (range.start + len).min(range.end);
                        Some((range.start as u32, (end - 1) as u32))
                    })
                    .collect();
                groups.push(Group {
                    base,
                    transition,
                    exempt,
                });
            }
        }
        Self {
            groups,
            ramps: set("rampbase", 20).zip(set("rampsmooth", 12)),
        }
    }
}

fn slope_tile(tile: u32, slope: u8, neighbors: [u8; 4], ramps: Option<(u32, u32)>) -> u32 {
    let Some((base, smooth)) = ramps else {
        return tile;
    };
    if !(1..=20).contains(&slope)
        || (!(base..base + 20).contains(&tile) && !(smooth..smooth + 12).contains(&tile))
    {
        return tile;
    }
    let pair = match slope {
        1 => Some((3, 1)),
        2 => Some((0, 2)),
        3 => Some((1, 3)),
        4 => Some((2, 0)),
        _ => None,
    };
    let mask = pair.map_or(0, |(a, b)| {
        u32::from(neighbors[a] == 0) | (u32::from(neighbors[b] == 0) << 1)
    });
    if mask == 0 {
        base.checked_add(u32::from(slope))
            .and_then(|n| n.checked_sub(1))
            .unwrap_or(tile)
    } else {
        smooth + (u32::from(slope) - 1) * 3 + mask - 1
    }
}

fn header(
    theater: &Theater,
    source: &impl ArchiveSource,
    cache: &mut BTreeMap<usize, Box<[Option<SubtileHeader>]>>,
    missing: &mut BTreeSet<usize>,
    tile: u32,
    subtile: u8,
) -> Option<SubtileHeader> {
    let tile = tile as usize;
    if missing.contains(&tile) {
        return None;
    }
    if let std::collections::btree_map::Entry::Vacant(entry) = cache.entry(tile) {
        match theater.read_subtiles(source, tile) {
            Ok(mut rows) => {
                rows.truncate(256);
                entry.insert(rows.into_boxed_slice());
            }
            Err(_) => {
                missing.insert(tile);
                return None;
            }
        }
    }
    cache
        .get(&tile)?
        .get(usize::from(subtile))
        .copied()
        .flatten()
}

pub(super) fn apply(
    cells: &mut [TerrainVisualCell],
    authored: &[IsoCell],
    sections: &Sections,
    theater: &Theater,
    source: &impl ArchiveSource,
    cache: &mut BTreeMap<usize, Box<[Option<SubtileHeader>]>>,
) {
    let config = Config::parse(sections, theater);
    if config.groups.is_empty() && config.ramps.is_none() {
        return;
    }
    let by_coord: BTreeMap<_, _> = cells
        .iter()
        .enumerate()
        .map(|(i, c)| (c.coord, i))
        .collect();
    let order: Vec<_> = authored
        .iter()
        .filter_map(|c| by_coord.get(&c.coord).copied())
        .collect();
    let mut slopes = vec![0u8; cells.len()];
    let mut missing = BTreeSet::new();
    for _ in 0..2 {
        for &index in &order {
            let cell = cells[index];
            slopes[index] = header(
                theater,
                source,
                cache,
                &mut missing,
                cell.tile_index,
                cell.subtile,
            )
            .map_or(0, |h| h.ramp_type);
            let adjacent = DIRECTIONS.map(|(dx, dy)| {
                by_coord
                    .get(&CellCoord {
                        x: cell.coord.x + dx,
                        y: cell.coord.y + dy,
                    })
                    .copied()
            });
            let neighbors = adjacent.map(|other| other.map_or(0, |i| cells[i].tile_index));
            let mut tile = cell.tile_index;
            for group in &config.groups {
                tile = group.fix(tile, neighbors);
            }
            tile = slope_tile(
                tile,
                slopes[index],
                adjacent.map(|other| other.map_or(0, |i| slopes[i])),
                config.ramps,
            );
            if header(theater, source, cache, &mut missing, tile, cell.subtile).is_some() {
                cells[index].tile_index = tile;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> (Sections, Theater) {
        let keys = "RoughTile=0\nRoughLAT=1\nSandTile=2\nSandLAT=3\nGreenTile=4\nGreenLAT=5\nPaveTile=6\nPaveLAT=7\nShorePieces=8\nWaterBridge=9\nMiscPaveTile=10\nMedians=11\nPavedRoads=12\nRampBase=13\nRampSmooth=14\n";
        let mut ini = format!("[General]\n{keys}");
        for (i, count) in [1, 16, 1, 16, 1, 16, 1, 16, 42, 2, 14, 14, 21, 20, 12]
            .into_iter()
            .enumerate()
        {
            ini.push_str(&format!(
                "[TileSet{i:04}]\nTilesInSet={count}\nFileName=t{i}\n"
            ));
        }
        let sections = native::ini(ini.as_bytes(), "fixture").unwrap();
        let theater = Theater::from_sections("fixture", &sections, "tem").unwrap();
        (sections, theater)
    }

    #[test]
    fn every_cardinal_mask_for_all_groups() {
        let (sections, theater) = config();
        let config = Config::parse(&sections, &theater);
        assert_eq!(config.groups.len(), 4);
        for group in config.groups {
            for mask in 0..16 {
                let neighbors = std::array::from_fn(|i| {
                    if mask & (1 << i) == 0 {
                        group.base
                    } else {
                        9999
                    }
                });
                let expected = if mask == 0 {
                    group.base
                } else {
                    group.transition + mask
                };
                assert_eq!(group.fix(group.base, neighbors), expected);
                assert_eq!(group.fix(group.transition + 15, neighbors), expected);
            }
        }
    }

    #[test]
    fn metadata_exemptions_and_missing_configuration() {
        let (sections, theater) = config();
        let config = Config::parse(&sections, &theater);
        assert_eq!(config.groups[2].exempt.len(), 2);
        assert_eq!(config.groups[3].exempt.len(), 3);
        for group in &config.groups[2..] {
            for &(first, last) in &group.exempt {
                for neighbor in [first, last] {
                    assert_eq!(
                        group.fix(group.base, [neighbor, group.base, group.base, group.base]),
                        group.base
                    );
                }
                assert_ne!(
                    group.fix(group.base, [9999, group.base, group.base, group.base]),
                    group.base
                );
            }
        }
        let empty = native::ini(b"[General]\nRoughTile=900\nRoughLAT=-1\n", "empty").unwrap();
        let parsed = Config::parse(&empty, &theater);
        assert!(parsed.groups.is_empty() && parsed.ramps.is_none());
        let lunar = Theater::from_sections("fixture", &sections, "lun").unwrap();
        assert_eq!(
            Config::parse(&sections, &lunar).groups[2].exempt,
            config.groups[2].exempt
        );
    }

    #[test]
    fn exemptions_stop_at_declared_tileset_end() {
        let ini = b"[General]\nGreenTile=0\nGreenLAT=1\nShorePieces=2\n[TileSet0000]\nTilesInSet=1\n[TileSet0001]\nTilesInSet=16\n[TileSet0002]\nTilesInSet=2\n[TileSet0003]\nTilesInSet=3\n";
        let sections = native::ini(ini, "short").unwrap();
        let theater = Theater::from_sections("short", &sections, "lun").unwrap();
        let group = &Config::parse(&sections, &theater).groups[0];
        assert_eq!(group.exempt, [(17, 18)]);
        assert_eq!(group.fix(group.base, [18, 0, 0, 0]), 0);
        assert_eq!(group.fix(group.base, [19, 0, 0, 0]), group.transition + 1);
    }

    #[test]
    fn ramp_direction_masks_and_missing_config() {
        let ramps = Some((100, 200));
        for slope in 1..=4u8 {
            let (a, b) = [(3, 1), (0, 2), (1, 3), (2, 0)][usize::from(slope - 1)];
            for mask in 0..4 {
                let mut neighbors = [1; 4];
                if mask & 1 != 0 {
                    neighbors[a] = 0;
                }
                if mask & 2 != 0 {
                    neighbors[b] = 0;
                }
                let expected = if mask == 0 {
                    100 + u32::from(slope) - 1
                } else {
                    200 + (u32::from(slope) - 1) * 3 + mask - 1
                };
                assert_eq!(slope_tile(100, slope, neighbors, ramps), expected);
                assert_eq!(slope_tile(200, slope, neighbors, ramps), expected);
            }
        }
        assert_eq!(slope_tile(300, 1, [0; 4], ramps), 300);
        assert_eq!(slope_tile(100, 1, [0; 4], None), 100);
        for tile in [100, 200] {
            assert_eq!(slope_tile(tile, 0, [0; 4], ramps), tile);
            assert_eq!(slope_tile(tile, 21, [0; 4], ramps), tile);
            assert_eq!(slope_tile(tile, 20, [0; 4], ramps), 119);
        }
    }

    #[test]
    fn two_ordered_sweeps_observe_updated_neighbor_slopes() {
        struct Source;
        impl ArchiveSource for Source {
            fn read(
                &self,
                _name: &str,
                _max: usize,
            ) -> Result<Option<engine_assets::SharedBytes>, engine_assets::AssetError> {
                let mut bytes = vec![0; 72];
                bytes[0..4].copy_from_slice(&1u32.to_le_bytes());
                bytes[4..8].copy_from_slice(&1u32.to_le_bytes());
                bytes[8..12].copy_from_slice(&60u32.to_le_bytes());
                bytes[12..16].copy_from_slice(&30u32.to_le_bytes());
                bytes[16..20].copy_from_slice(&20u32.to_le_bytes());
                bytes[62] = 1;
                Ok(Some(engine_assets::SharedBytes::from(
                    std::sync::Arc::<[u8]>::from(bytes),
                )))
            }
        }
        let ini = b"[General]\nRampBase=0\nRampSmooth=1\n[TileSet0000]\nTilesInSet=20\nFileName=r\n[TileSet0001]\nTilesInSet=12\nFileName=s\n";
        let sections = native::ini(ini, "fixture").unwrap();
        let theater = Theater::from_sections("fixture", &sections, "tem").unwrap();
        let mut cells: Vec<_> = [1, 2]
            .into_iter()
            .map(|x| TerrainVisualCell {
                coord: CellCoord { x, y: 1 },
                tile_index: 0,
                subtile: 0,
                ramp: Some(1),
            })
            .collect();
        let authored: Vec<_> = cells
            .iter()
            .map(|cell| IsoCell {
                coord: cell.coord,
                tile: 0,
                subtile: 0,
                height: 0,
            })
            .collect();
        apply(
            &mut cells,
            &authored,
            &sections,
            &theater,
            &Source,
            &mut BTreeMap::new(),
        );
        assert_eq!(
            cells.iter().map(|cell| cell.tile_index).collect::<Vec<_>>(),
            [20, 21]
        );
    }
}
