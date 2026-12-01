//! Conservative ground-track projection of retail maps.
use crate::{
    CellCoord, MapError, StaticMap, TerrainCell,
    native::{self, NativeMap, Sections},
    theater::Theater,
};
use engine_assets::{ArchiveSource, DirectorySource, SharedBytes, mix_archive::MixArchive};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

struct Sources {
    loose: DirectorySource,
    archives: Vec<MixArchive>,
}
impl ArchiveSource for Sources {
    fn read(
        &self,
        name: &str,
        max: usize,
    ) -> Result<Option<SharedBytes>, engine_assets::AssetError> {
        if let Some(v) = self.loose.read(name, max)? {
            return Ok(Some(v));
        }
        for archive in &self.archives {
            if let Some(v) = archive.read(name, max)? {
                return Ok(Some(v));
            }
        }
        Ok(None)
    }
}
fn err(source: &str, section: &str, msg: impl Into<String>) -> MapError {
    MapError::new(source, section, None, msg)
}
fn need(source: &impl ArchiveSource, name: &str, max: usize) -> Result<SharedBytes, MapError> {
    source
        .read(name, max)
        .map_err(|e| err(name, "source", e.to_string()))?
        .ok_or_else(|| err(name, "source", "asset not found"))
}
fn source_stack(root: impl AsRef<Path>) -> Result<Sources, MapError> {
    let loose =
        DirectorySource::open(root).map_err(|e| err("asset directory", "source", e.to_string()))?;
    let mut outer = Vec::new();
    for name in ["ra2md.mix", "ra2.mix"] {
        let b = need(&loose, name, 1024 * 1024 * 1024)?;
        outer.push(MixArchive::from_shared(b).map_err(|e| err(name, "MIX", e.to_string()))?);
    }
    let mut archives = Vec::new();
    // The shipped YR patch overrides entries from the base archives; loose
    // files remain first. Other mod archive precedence is outside M1.
    if let Some(patch) = loose
        .read("expandmd01.mix", 1024 * 1024 * 1024)
        .map_err(|e| err("expandmd01.mix", "source", e.to_string()))?
    {
        archives.push(
            MixArchive::from_shared(patch)
                .map_err(|e| err("expandmd01.mix", "MIX", e.to_string()))?,
        );
    }
    for name in [
        "localmd.mix",
        "local.mix",
        "temperat.mix",
        "tem.mix",
        "isotemmd.mix",
        "isotemp.mix",
        "snowmd.mix",
        "snow.mix",
        "sno.mix",
        "isosnomd.mix",
        "isosnow.mix",
        "urban.mix",
        "urb.mix",
        "isourbmd.mix",
        "isourb.mix",
        "lunar.mix",
        "lun.mix",
        "isolunmd.mix",
        "isolun.mix",
        "desert.mix",
        "des.mix",
        "isodesmd.mix",
        "isodes.mix",
        "urbann.mix",
        "ubn.mix",
        "isoubnmd.mix",
        "isoubn.mix",
    ] {
        if let Some(b) = loose
            .read(name, 1024 * 1024 * 1024)
            .map_err(|e| err(name, "source", e.to_string()))?
        {
            archives.push(MixArchive::from_shared(b).map_err(|e| err(name, "MIX", e.to_string()))?);
            continue;
        }
        for outer_mix in &outer {
            if let Some(child) = outer_mix
                .nested_archive_by_id(engine_assets::mix_hash::mix_hash(name))
                .map_err(|e| err(name, "MIX", e.to_string()))?
            {
                archives.push(child);
                break;
            }
        }
    }
    archives.extend(outer);
    Ok(Sources { loose, archives })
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
// Native reserved overlay identities from VERA20K src/rules/overlay_types.rs
// `is_bridge_overlay_index`, commit 2b49b6823e1c627791533f2c183bc63c14ee5458.
fn wall_or_bridge(id: u8) -> bool {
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
// VERA20K src/map/corner_heights.rs at 2b49b6823e1c627791533f2c183bc63c14ee5458,
// GPL-3.0-only; see NOTICE.md. Corners are NW, NE, SE, SW.
const RAMP: [[i32; 4]; 19] = [
    [0, 0, 0, 0],
    [0, 15, 15, 0],
    [0, 0, 15, 15],
    [15, 0, 0, 15],
    [15, 15, 0, 0],
    [0, 0, 15, 0],
    [0, 0, 0, 15],
    [15, 0, 0, 0],
    [0, 15, 0, 0],
    [0, 15, 15, 15],
    [15, 0, 15, 15],
    [15, 15, 0, 15],
    [15, 15, 15, 0],
    [0, 15, 30, 15],
    [15, 0, 15, 30],
    [30, 15, 0, 15],
    [15, 30, 15, 0],
    [0, 15, 0, 15],
    [15, 0, 15, 0],
];
fn matching_edge(a: (i16, u8), b: (i16, u8), direction: usize) -> bool {
    let (Some(ac), Some(bc)) = (RAMP.get(usize::from(a.1)), RAMP.get(usize::from(b.1))) else {
        return false;
    };
    let (ai, bi) = match direction {
        0 => ([1, 2], [0, 3]),
        1 => ([3, 2], [0, 1]),
        2 => ([0, 3], [1, 2]),
        3 => ([0, 1], [3, 2]),
        _ => return false,
    };
    (0..2).all(|i| i32::from(a.0) * 15 + ac[ai[i]] == i32::from(b.0) * 15 + bc[bi[i]])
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
    pub header: native::MapHeader,
}
/// Open a named retail MIX entry and construct its conservative GroundTrack map.
pub fn load_retail_map(
    asset_dir: impl AsRef<Path>,
    mix_name: &str,
    entry_name: &str,
) -> Result<LoadedMap, MapError> {
    let sources = source_stack(asset_dir)?;
    let archive_bytes = need(&sources.loose, mix_name, 1024 * 1024 * 1024)?;
    let archive =
        MixArchive::from_shared(archive_bytes).map_err(|e| err(mix_name, "MIX", e.to_string()))?;
    let bytes = need(&archive, entry_name, 16 * 1024 * 1024)?;
    project_bytes(&sources, entry_name, &bytes)
}

/// Project a loose map file using the same asset resolution as MIX entries.
pub fn load_loose_map(asset_dir: impl AsRef<Path>, map_path: &Path) -> Result<LoadedMap, MapError> {
    use std::io::Read;
    let source = map_path.to_string_lossy();
    let sources = source_stack(asset_dir)?;
    let file = std::fs::File::open(map_path).map_err(|e| err(&source, "source", e.to_string()))?;
    let mut bytes = Vec::new();
    file.take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| err(&source, "source", e.to_string()))?;
    if bytes.len() > 16 * 1024 * 1024 {
        return Err(err(&source, "source", "map exceeds size limit"));
    }
    project_bytes(&sources, &source, &bytes)
}

fn project_bytes(sources: &Sources, entry_name: &str, bytes: &[u8]) -> Result<LoadedMap, MapError> {
    let parsed = native::parse_native_map(entry_name, bytes)?;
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
    let theater = Theater::from_ini(&ini_name, &theater_bytes, ext)?;
    let theater_sections = native::ini(&theater_bytes, &ini_name)?;
    let clear: usize = native::value(&theater_sections, "general", "cleartile")
        .unwrap_or("0")
        .parse()
        .map_err(|_| err(&ini_name, "General", "invalid ClearTile"))?;
    let rules_bytes = need(sources, "rulesmd.ini", 16 * 1024 * 1024)?;
    let mut rules = native::ini(&rules_bytes, "rulesmd.ini")?;
    let map_ini = native::ini(bytes, entry_name)?;
    for (section, entries) in map_ini {
        rules.entry(section).or_default().extend(entries);
    }
    project(parsed, &theater, sources, &rules, clear, entry_name)
}
fn project(
    parsed: NativeMap,
    theater: &Theater,
    source: &impl ArchiveSource,
    rules: &Sections,
    clear: usize,
    name: &str,
) -> Result<LoadedMap, MapError> {
    let overlays = overlay_names(rules);
    let land_names = [
        "clear", "ice", "tunnel", "railroad", "rock", "water", "beach", "road", "rough",
        "tiberium", "wall",
    ];
    let passable: BTreeMap<_, _> = land_names
        .into_iter()
        .map(|name| (name, track(rules, name)))
        .collect();
    let mut overlay_blocked = [true; 255];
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
        overlay_blocked[id] = wall_or_bridge(id as u8)
            || enabled(native::value(rules, typ, "wall"), false)
            || enabled(native::value(rules, typ, "isarock"), false)
            || (uses_overlay
                && (matches!(overlay_land.as_str(), "water" | "rock" | "wall" | "tunnel")
                    || !passable
                        .get(overlay_land.as_str())
                        .copied()
                        .unwrap_or(false)));
    }
    let mut cache = BTreeMap::new();
    let mut translated_tiles = BTreeMap::new();
    let mut cells = BTreeMap::new();
    let bounds = playfield(&parsed.header, name)?;
    let terrain: BTreeSet<_> = parsed.terrain.iter().map(|v| v.0).collect();
    for cell in &parsed.cells {
        if !playable(cell.coord, bounds) {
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
        let mut blocked = match subheader {
            None => true,
            Some(h) => {
                land(h.terrain_type).is_none_or(|land| {
                    matches!(land, "water" | "rock" | "wall" | "tunnel")
                        || !passable.get(land).copied().unwrap_or(false)
                }) || usize::from(h.ramp_type) >= RAMP.len()
            }
        };
        blocked |= terrain.contains(&cell.coord);
        if let Some(packed) = &parsed.overlay {
            let idx = cell.coord.y as usize * 512 + cell.coord.x as usize;
            if let Some(&overlay) = packed.get(idx)
                && overlay != 255
            {
                blocked |= overlay_blocked[usize::from(overlay)];
            }
        }
        if cells
            .insert(
                cell.coord,
                (
                    TerrainCell {
                        height: i16::from(cell.height as i8),
                        blocked,
                        edges: 0,
                    },
                    subheader.map_or(255, |h| h.ramp_type),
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
    for (&coord, &(mut_cell, slope)) in &cells {
        let mut cell = mut_cell;
        if !cell.blocked {
            for (bit, (dx, dy)) in directions.into_iter().enumerate() {
                if cells
                    .get(&CellCoord {
                        x: coord.x + dx,
                        y: coord.y + dy,
                    })
                    .is_some_and(|(other, other_slope)| {
                        !other.blocked
                            && matching_edge(
                                (cell.height, slope),
                                (other.height, *other_slope),
                                bit,
                            )
                    })
                {
                    cell.edges |= 1 << bit;
                }
            }
        }
        out.push((coord, cell));
    }
    Ok(LoadedMap {
        map: StaticMap::from_cells(out)?,
        header: parsed.header,
    })
}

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
