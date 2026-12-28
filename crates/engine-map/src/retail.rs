// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

//! Conservative projection of retail map substrates and hard obstacles.
use crate::{
    CellCoord, MapError, StaticMap, TerrainCell, matching_edge,
    native::{self, NativeMap, Sections},
    theater::{Theater, TileFamily},
};
use engine_assets::{ArchiveSource, SharedBytes};
use std::collections::{BTreeMap, BTreeSet};

mod lat;
pub use lat::border_mask;
mod lighting;
pub use lighting::MapLighting;

fn err(source: &str, section: &str, msg: impl Into<String>) -> MapError {
    MapError::new(source, section, None, msg)
}
fn need(source: &impl ArchiveSource, name: &str, max: usize) -> Result<SharedBytes, MapError> {
    source
        .read(name, max)
        .map_err(|e| err(name, "source", e.to_string()))?
        .ok_or_else(|| err(name, "source", "asset not found"))
}
fn enabled(value: Option<&str>, default: bool) -> bool {
    value.map_or(default, |s| {
        matches!(s.to_ascii_lowercase().as_str(), "yes" | "true" | "1")
    })
}
fn track(rules: &Sections, land: &str) -> bool {
    if !rules.contains_key(land) {
        return false;
    }
    let Some(s) = native::value(rules, land, "track") else {
        return true;
    };
    let s = s.trim().trim_end_matches('%');
    s.parse::<f64>().is_ok_and(|n| n.is_finite() && n > 0.0)
}
fn land(raw: u8) -> Option<&'static str> {
    [
        "clear", "ice", "ice", "ice", "ice", "tunnel", "railroad", "rock", "rock", "water",
        "beach", "road", "road", "clear", "rough", "rock",
    ]
    .get(raw as usize)
    .copied()
}
// The TMP categories collapse to the stable simulation material codes. Tunnel
// remains a hard obstacle until layered navigation exists.
pub fn material(raw: u8) -> Option<u8> {
    [0, 7, 7, 7, 7, 0, 1, 5, 5, 3, 4, 1, 1, 0, 2, 5]
        .get(usize::from(raw))
        .copied()
}
fn overlay_material(land: &str) -> Option<u8> {
    Some(match land {
        "clear" => 0,
        "road" | "railroad" => 1,
        "rough" => 2,
        "water" => 3,
        "beach" => 4,
        "rock" => 5,
        "ice" => 7,
        _ => return None,
    })
}
fn classified_material(family: TileFamily, raw: u8) -> Option<u8> {
    let original = material(raw)?;
    Some(match (family, original) {
        (TileFamily::Cliff, 5) => 6,
        (TileFamily::Paving, 0..=2) => 8,
        _ => original,
    })
}
// Native reserved overlay identities from VERA20K src/rules/overlay_types.rs
// `is_bridge_overlay_index`, commit 2b49b6823e1c627791533f2c183bc63c14ee5458.
pub fn is_bridge_overlay(id: u8) -> bool {
    matches!(id,24|25|237|238|74..=101|122..=125|205..=236)
}

fn overlay_names(rules: &Sections) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut names = Vec::new();
    if let Some(rows) = rules.get("overlaytypes") {
        for (_, name) in rows {
            let name = name.to_ascii_lowercase();
            if seen.insert(name.clone()) {
                names.push(name);
            }
        }
    }
    names
}
fn playfield(h: &native::MapHeader, source: &str) -> Result<[i32; 5], MapError> {
    let w = h.size[2];
    let mh = h.size[3];
    let [raw_x, raw_y, raw_w, raw_h] = h.local_size;
    let clip_x = i64::from(raw_x).max(0);
    let clip_y = i64::from(raw_y).max(0);
    let end_x = (i64::from(raw_x) + i64::from(raw_w)).min(i64::from(w));
    let end_y = (i64::from(raw_y) + i64::from(raw_h)).min(i64::from(mh));
    if end_x <= clip_x || end_y <= clip_y {
        return Err(err(source, "Map", "empty LocalSize"));
    }
    let left = (clip_x as i32).max(2);
    let top = (clip_y as i32).max(2);
    let width = ((end_x - clip_x) as i32).min(w - left - 2);
    let height = ((end_y - clip_y) as i32).min(mh - top - 6);
    if width <= 0 || height <= 0 {
        return Err(err(source, "Map", "empty playfield after margins"));
    }
    Ok([w, left, top, width, height])
}
fn playable(c: CellCoord, [w, left, top, width, height]: [i32; 5]) -> bool {
    let sum = c.x + c.y;
    let diff = c.x - c.y;
    w + 2 * top < sum
        && sum <= w + 2 + 2 * (top + height)
        && diff < 2 * (width + left) - w
        && -diff < w - 2 * left
}
/// Result of the M1 GroundTrack projection. The retained header exposes source bounds.
pub struct LoadedMap {
    pub map: StaticMap,
    /// Presentation-only profile from the already parsed map.
    pub lighting: Option<MapLighting>,
    pub header: native::MapHeader,
    pub visuals: TerrainVisuals,
    pub objects: RetailObjects,
}

impl LoadedMap {
    /// Test native LocalSize even when no terrain record exists at this coordinate.
    pub fn playable_area_contains(&self, coord: CellCoord) -> bool {
        let width = self.header.size[2];
        let height = self.header.size[3];
        width > 0
            && height > 0
            && width.checked_add(height).is_some_and(|sum| sum <= 512)
            && (0..512).contains(&coord.x)
            && (0..512).contains(&coord.y)
            && playfield(&self.header, "map").is_ok_and(|bounds| playable(coord, bounds))
    }
}

#[derive(Default)]
pub struct ProjectionOptions {
    /// Retain explicitly authored terrain outside LocalSize without extending visuals.
    pub retain_outside_playable: bool,
    /// Footprints of outside-anchored structures, resolved from compiled rules.
    pub outside_structure_cells: Vec<CellCoord>,
    pub dynamic_walls: Vec<String>,
    pub dynamic_crates: Vec<String>,
    pub dynamic_terrain: Vec<String>,
}

#[derive(Default)]
pub struct RetailObjects {
    pub overlays: Vec<OverlayRecord>,
    pub terrain: Vec<TerrainRecord>,
    /// Unfiltered structure placements; the caller selects and validates them.
    pub structures: Vec<native::StructureRecord>,
}

/// Damage stage stored in the upper four bits of a wall's overlay data.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WallDamageStage(pub u8);

/// The one entity authority selected for a native overlay record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OverlayEntityKind {
    Wall,
    Crate,
    /// Explicit scenario pickup, independent of match-generated supplies.
    AuthoredPickup,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlayRecord {
    pub cell: CellCoord,
    pub id: u8,
    pub name: Option<String>,
    pub data: Option<u8>,
    pub wall: bool,
    pub tiberium: bool,
    pub crate_type: bool,
    /// The caller must materialize this record as an entity or reject the scene.
    pub entity_selected: Option<OverlayEntityKind>,
}

impl OverlayRecord {
    pub fn wall_damage_stage(&self) -> Option<WallDamageStage> {
        self.wall
            .then_some(self.data)
            .flatten()
            .map(|data| WallDamageStage(data >> 4))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainRecord {
    pub cell: CellCoord,
    pub name: String,
    /// The caller must materialize this record as an entity or reject the scene.
    pub entity_selected: bool,
}

/// Non-authoritative terrain data for the same playable cells as `map`.
/// Cells are sorted by coordinate; `StaticMap::cells` uses chunk order, so
/// consumers must associate the two by coordinate rather than by position.
pub struct TerrainVisuals {
    pub theater: Theater,
    pub cells: Vec<TerrainVisualCell>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TerrainVisualCell {
    pub coord: CellCoord,
    /// Current theater tile index after legacy translation and clear fallback.
    pub tile_index: u32,
    /// Selected subtile; clear fallback uses subtile zero.
    pub subtile: u8,
    /// None means the TMP header has no such subtile; it is not a flat ramp.
    pub ramp: Option<u8>,
}
/// Project map bytes using assets supplied by the caller.
pub fn project_map(
    entry_name: &str,
    bytes: &[u8],
    sources: &impl ArchiveSource,
) -> Result<LoadedMap, MapError> {
    project_map_with_options(entry_name, bytes, sources, &ProjectionOptions::default())
}

pub fn project_map_with_options(
    entry_name: &str,
    bytes: &[u8],
    sources: &impl ArchiveSource,
    options: &ProjectionOptions,
) -> Result<LoadedMap, MapError> {
    project_for_conversion(entry_name, bytes, sources, options, false, |_, _, _| Ok(()))
}

/// Project a scenario whose sparse authored cells overlay clear playable ground.
/// Existing retail importers retain their historical explicit-cell projection.
pub fn project_scenario_map(
    entry_name: &str,
    bytes: &[u8],
    sources: &impl ArchiveSource,
    options: &ProjectionOptions,
) -> Result<LoadedMap, MapError> {
    project_for_conversion(entry_name, bytes, sources, options, true, |_, _, _| Ok(()))
}

/// Allow an offline compiler to normalize authored records against the resolved
/// theater before sparse fill. No room state or gameplay IDs participate.
pub fn project_for_conversion(
    entry_name: &str,
    bytes: &[u8],
    sources: &impl ArchiveSource,
    options: &ProjectionOptions,
    fill: bool,
    prepare: impl FnOnce(&mut NativeMap, &Theater, &[u8]) -> Result<(), MapError>,
) -> Result<LoadedMap, MapError> {
    let map_ini = native::ini(bytes, entry_name)?;
    let mut parsed = native::parse_native_sections(entry_name, &map_ini)?;
    if fill
        && (native::value(&map_ini, "map", "fill")
            .is_some_and(|v| !v.eq_ignore_ascii_case("clear"))
            || native::value(&map_ini, "map", "level").is_some_and(|v| v.trim() != "0"))
    {
        return Err(err(
            entry_name,
            "Map",
            "scenario fill supports only clear ground at level 0",
        ));
    }
    let (control, ext) = match parsed.header.theater.to_ascii_uppercase().as_str() {
        "TEMPERATE" => ("temperat", "tem"),
        "SNOW" => ("snow", "sno"),
        "URBAN" => ("urban", "urb"),
        "NEWURBAN" => ("urbann", "ubn"),
        "DESERT" => ("desert", "des"),
        "LUNAR" => ("lunar", "lun"),
        _ => return Err(err(entry_name, "Map", "unsupported theater")),
    };
    let ini_name = format!("{control}md.ini");
    let fallback = format!("{control}.ini");
    let (ini_name, theater_bytes) = match sources
        .read(&ini_name, 16 * 1024 * 1024)
        .map_err(|e| err(&ini_name, "source", e.to_string()))?
    {
        Some(v) => (ini_name, v),
        None => {
            let v = need(sources, &fallback, 16 * 1024 * 1024)?;
            (fallback, v)
        }
    };
    let theater_sections = native::ini(&theater_bytes, &ini_name)?;
    let theater = Theater::from_sections(&ini_name, &theater_sections, ext)?;
    prepare(&mut parsed, &theater, &theater_bytes)?;
    let clear: usize = native::value(&theater_sections, "general", "cleartile")
        .unwrap_or("0")
        .parse()
        .map_err(|_| err(&ini_name, "General", "invalid ClearTile"))?;
    if fill {
        let bounds = playfield(&parsed.header, entry_name)?;
        let existing: BTreeSet<_> = parsed.cells.iter().map(|cell| cell.coord).collect();
        let extent = parsed.header.size[2] + parsed.header.size[3];
        for x in 0..=extent {
            for y in 0..=extent {
                let coord = CellCoord { x, y };
                if playable(coord, bounds) && !existing.contains(&coord) {
                    parsed.cells.push(native::IsoCell {
                        coord,
                        // The sentinel selects the theater's already translated ClearTile.
                        tile: 65535,
                        subtile: 0,
                        height: 0,
                    });
                }
            }
        }
    }
    let lighting = lighting::parse(&map_ini);
    let rules_bytes = need(sources, "rulesmd.ini", 16 * 1024 * 1024)?;
    let mut rules = native::ini(&rules_bytes, "rulesmd.ini")?;
    for (section, entries) in map_ini {
        rules.entry(section).or_default().extend(entries);
    }
    let mut result = project(
        parsed,
        (theater, &theater_sections),
        sources,
        &rules,
        clear,
        entry_name,
        options,
    )?;
    result.lighting = lighting;
    Ok(result)
}
fn project(
    parsed: NativeMap,
    (theater, theater_sections): (Theater, &Sections),
    source: &impl ArchiveSource,
    rules: &Sections,
    clear: usize,
    name: &str,
    options: &ProjectionOptions,
) -> Result<LoadedMap, MapError> {
    let overlays = overlay_names(rules);
    let land_names = [
        "clear", "ice", "tunnel", "railroad", "rock", "water", "beach", "road", "rough",
        "tiberium", "wall",
    ];
    // A Track cost of zero on water or beach restricts a movement class, not
    // the whole map. Preserve those surfaces and their edges for other movers.
    let passable: BTreeMap<_, _> = land_names
        .into_iter()
        .map(|name| {
            let open = match name {
                "water" | "beach" => true,
                "rock" | "wall" | "tunnel" => false,
                _ => track(rules, name),
            };
            (name, open)
        })
        .collect();
    let land_blocked = |name: &str| !passable.get(name).copied().unwrap_or(false);
    let mut overlay_blocked = [true; 255];
    let mut overlay_materials = [None; 255];
    for (id, typ) in overlays.iter().enumerate().take(255) {
        let overlay_land = native::value(rules, typ, "land")
            .map(str::to_ascii_lowercase)
            .unwrap_or_else(|| {
                if enabled(native::value(rules, typ, "tiberium"), false) {
                    "tiberium".to_owned()
                } else {
                    "clear".to_owned()
                }
            });
        let uses_overlay = enabled(native::value(rules, typ, "nousetilelandtype"), true)
            || matches!(overlay_land.as_str(), "wall" | "railroad");
        if uses_overlay
            && !is_bridge_overlay(id as u8)
            && !enabled(native::value(rules, typ, "wall"), false)
            && !enabled(native::value(rules, typ, "isarock"), false)
            && !enabled(native::value(rules, typ, "tiberium"), false)
            && native::value(rules, typ, "land").is_some()
        {
            overlay_materials[id] = overlay_material(&overlay_land);
        }
        overlay_blocked[id] = !is_bridge_overlay(id as u8)
            && (enabled(native::value(rules, typ, "wall"), false)
                || enabled(native::value(rules, typ, "isarock"), false)
                || (uses_overlay && (overlay_land == "water" || land_blocked(&overlay_land))));
    }
    let mut cache = BTreeMap::new();
    let mut translated_tiles = BTreeMap::new();
    let mut cells = BTreeMap::new();
    let mut structure_only = Vec::new();
    let mut fixtures = Vec::new();
    let bounds = playfield(&parsed.header, name)?;
    let dynamic_walls: BTreeSet<_> = options
        .dynamic_walls
        .iter()
        .map(|name| name.to_ascii_lowercase())
        .collect();
    let dynamic_terrain: BTreeSet<_> = options
        .dynamic_terrain
        .iter()
        .map(|name| name.to_ascii_lowercase())
        .collect();
    let dynamic_crates: BTreeSet<_> = options
        .dynamic_crates
        .iter()
        .map(|name| name.to_ascii_lowercase())
        .collect();
    let outside_structures: BTreeSet<_> = options.outside_structure_cells.iter().copied().collect();
    let mut terrain = BTreeMap::<CellCoord, Vec<&str>>::new();
    for (cell, name) in &parsed.terrain {
        terrain.entry(*cell).or_default().push(name);
    }
    let mut objects = RetailObjects {
        structures: parsed.structures.clone(),
        ..RetailObjects::default()
    };
    for cell in &parsed.cells {
        let in_playable = playable(cell.coord, bounds);
        if !in_playable && !options.retain_outside_playable {
            continue;
        }
        let translated = match translated_tiles.get(&cell.tile) {
            Some(&v) => v,
            None => {
                let v = theater.translate(cell.tile)?;
                translated_tiles.insert(cell.tile, v);
                v
            }
        };
        let (id, sub) = if translated < 0 || translated == 65535 {
            (clear, 0)
        } else {
            (translated as usize, usize::from(cell.subtile))
        };
        if let std::collections::btree_map::Entry::Vacant(e) = cache.entry(id) {
            let mut headers = theater
                .read_subtiles(source, id)
                .map_err(|e| MapError::new(name, "IsoMapPack5", Some(cell.coord), e.to_string()))?;
            headers.truncate(256);
            e.insert(headers.into_boxed_slice());
        }
        let subheader = cache.get(&id).and_then(|v| v.get(sub)).copied().flatten();
        let mut land_type = subheader
            .and_then(|h| classified_material(theater.tile_family(id), h.terrain_type))
            .unwrap_or(0);
        let mut blocked = subheader
            .is_none_or(|h| h.ramp_type > 20 || land(h.terrain_type).is_none_or(land_blocked));
        let valid_substrate =
            subheader.is_some_and(|h| h.ramp_type <= 20 && land(h.terrain_type).is_some());
        let mut anchor = false;
        if let Some(entries) = terrain.get(&cell.coord) {
            for &name in entries {
                let entity_selected =
                    in_playable && dynamic_terrain.contains(&name.to_ascii_lowercase());
                if in_playable {
                    objects.terrain.push(TerrainRecord {
                        cell: cell.coord,
                        name: name.to_owned(),
                        entity_selected,
                    });
                }
                anchor = entity_selected && valid_substrate && entries.len() == 1;
                blocked |= !entity_selected;
            }
        }
        if let Some(packed) = &parsed.overlay {
            let idx = cell.coord.y as usize * 512 + cell.coord.x as usize;
            if let Some(&overlay) = packed.get(idx)
                && overlay != 255
            {
                let typ = overlays.get(usize::from(overlay));
                let wall = typ.is_some_and(|typ| enabled(native::value(rules, typ, "wall"), false));
                let tiberium =
                    typ.is_some_and(|typ| enabled(native::value(rules, typ, "tiberium"), false));
                let crate_type =
                    typ.is_some_and(|typ| enabled(native::value(rules, typ, "crate"), false));
                let selected_wall =
                    in_playable && wall && typ.is_some_and(|typ| dynamic_walls.contains(typ));
                let selected_crate = in_playable
                    && crate_type
                    && typ.is_some_and(|typ| dynamic_crates.contains(typ));
                let entity_selected = match (selected_wall, selected_crate) {
                    (true, true) => {
                        return Err(MapError::new(
                            name,
                            "OverlayPack",
                            Some(cell.coord),
                            "overlay selected as both wall and crate",
                        ));
                    }
                    (true, false) => Some(OverlayEntityKind::Wall),
                    (false, true) => Some(OverlayEntityKind::Crate),
                    (false, false) => None,
                };
                if in_playable {
                    objects.overlays.push(OverlayRecord {
                        cell: cell.coord,
                        id: overlay,
                        name: typ.cloned(),
                        data: parsed.overlay_data.as_ref().map(|data| data[idx]),
                        wall,
                        tiberium,
                        crate_type,
                        entity_selected,
                    });
                }
                let obstacle = overlay_blocked[usize::from(overlay)] && entity_selected.is_none();
                // Rocks remain part of the substrate. A fixture above them
                // must not grant a route through the substrate when it is removed.
                if anchor
                    && obstacle
                    && !typ.is_some_and(|ty| enabled(native::value(rules, ty, "isarock"), false))
                {
                    return Err(MapError::new(
                        name,
                        "Terrain",
                        Some(cell.coord),
                        "static overlay conflicts with fixture",
                    ));
                }
                blocked |= obstacle;
                if entity_selected != Some(OverlayEntityKind::Crate)
                    && let Some(material) = overlay_materials[usize::from(overlay)]
                {
                    land_type = material;
                }
            }
        }
        if anchor && blocked {
            fixtures.push(cell.coord);
        }
        if options.retain_outside_playable && outside_structures.contains(&cell.coord) {
            if !blocked {
                structure_only.push(cell.coord);
            }
            blocked = true;
        }
        if cells
            .insert(
                cell.coord,
                (
                    TerrainCell {
                        ramp: subheader
                            .map_or(0, |h| if h.ramp_type <= 20 { h.ramp_type } else { 0 }),
                        height: i16::from(cell.height as i8),
                        blocked,
                        edges: 0,
                        land_type,
                    },
                    TerrainVisualCell {
                        coord: cell.coord,
                        // A successful filename lookup above bounds id by the
                        // theater's maximum 65,535 entries.
                        tile_index: id as u32,
                        subtile: sub as u8,
                        ramp: subheader.map(|h| h.ramp_type),
                    },
                ),
            )
            .is_some()
        {
            return Err(MapError::new(
                name,
                "IsoMapPack5",
                Some(cell.coord),
                "duplicate cell",
            ));
        }
    }
    let directions = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let mut out = Vec::with_capacity(cells.len());
    let mut visual_cells = Vec::with_capacity(cells.len());
    for (&coord, &(mut_cell, visual)) in &cells {
        let mut cell = mut_cell;
        if !cell.blocked {
            for (bit, (dx, dy)) in directions.into_iter().enumerate() {
                if cells
                    .get(&CellCoord {
                        x: coord.x + dx,
                        y: coord.y + dy,
                    })
                    .is_some_and(|(other, other_visual)| {
                        !other.blocked
                            && matching_edge(
                                (cell.height, visual.ramp.unwrap_or(255)),
                                (other.height, other_visual.ramp.unwrap_or(255)),
                                bit,
                            )
                    })
                {
                    cell.edges |= 1 << bit;
                }
            }
        }
        let in_playable = playable(coord, bounds);
        out.push((coord, cell, in_playable));
        if in_playable {
            visual_cells.push(visual);
        }
    }
    lat::apply(
        &mut visual_cells,
        &parsed.cells,
        theater_sections,
        &theater,
        source,
        &mut cache,
    );
    Ok(LoadedMap {
        lighting: None,
        map: if options.retain_outside_playable {
            StaticMap::from_cells_with_playability(out)?
                .with_clipped_structure_only(&structure_only)
        } else {
            StaticMap::from_cells(
                out.into_iter()
                    .map(|(coord, cell, _)| (coord, cell))
                    .collect(),
            )?
        }
        .with_fixture_anchors(&fixtures)?,
        header: parsed.header,
        visuals: TerrainVisuals {
            theater,
            cells: visual_cells,
        },
        objects,
    })
}

#[cfg(test)]
mod visual_tests;

#[cfg(test)]
mod tests {
    use super::{matching_edge, playfield};
    use crate::native::MapHeader;
    #[test]
    fn shared_ramp_corners_admit_a_slope_but_reject_a_cliff() {
        assert!(matching_edge((0, 0), (0, 1), 0));
        assert!(matching_edge((0, 1), (1, 0), 0));
        assert!(matching_edge((1, 0), (0, 1), 2));
        assert!(!matching_edge((0, 0), (1, 0), 0));
        assert!(!matching_edge((0, 0), (0, 255), 0));
        assert!(matching_edge((0, 19), (0, 20), 0));
        assert!(!matching_edge((0, 19), (0, 0), 0));
    }
    #[test]
    fn negative_local_origin_is_clipped_before_margins() {
        let h = MapHeader {
            theater: "TEMPERATE".into(),
            size: [0, 0, 80, 85],
            local_size: [-10, 5, 15, 73],
        };
        assert_eq!(playfield(&h, "test").unwrap(), [80, 2, 5, 5, 73]);
        let empty = MapHeader {
            local_size: [-20, 5, 5, 73],
            ..h
        };
        assert!(playfield(&empty, "test").is_err());
    }
}
