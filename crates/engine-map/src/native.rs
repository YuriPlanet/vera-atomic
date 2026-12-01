//! Bounded parsing of retail map records. Geometry is not yet a navigation map.
use crate::{CellCoord, MapError, base64, lcw, lzo};
use engine_assets::{ArchiveSource, DirectorySource, mix_archive::MixArchive};
use std::collections::BTreeMap;
use std::path::Path;

const MAX_MAP: usize = 16 * 1024 * 1024;
const GRID: usize = 512;
const MAX_ISO: usize = GRID * GRID * 11 + 4;

#[derive(Clone, Debug)]
pub struct MapHeader {
    pub theater: String,
    pub size: [i32; 4],
    pub local_size: [i32; 4],
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IsoCell {
    pub coord: CellCoord,
    pub tile: i32,
    pub subtile: u8,
    pub height: u8,
}
#[derive(Clone, Debug)]
pub struct NativeMap {
    pub header: MapHeader,
    pub cells: Vec<IsoCell>,
    pub overlay: Option<Vec<u8>>,
    pub overlay_data: Option<Vec<u8>>,
    pub terrain: Vec<(CellCoord, String)>,
}

pub(crate) type Sections = BTreeMap<String, Vec<(String, String)>>;
fn error(source: &str, section: &str, reason: impl Into<String>) -> MapError {
    MapError::new(source, section, None, reason)
}
pub(crate) fn ini(bytes: &[u8], source: &str) -> Result<Sections, MapError> {
    if bytes.len() > MAX_MAP {
        return Err(error(source, "INI", "map exceeds size limit"));
    }
    let text = String::from_utf8_lossy(bytes);
    let mut sections = Sections::new();
    let mut section = String::new();
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("").trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            sections.entry(section.clone()).or_default();
        } else if let Some((key, value)) = line.split_once('=') {
            sections
                .entry(section.clone())
                .or_default()
                .push((key.trim().to_ascii_lowercase(), value.trim().to_owned()));
        }
    }
    Ok(sections)
}
pub(crate) fn value<'a>(s: &'a Sections, section: &str, key: &str) -> Option<&'a str> {
    s.get(section)?
        .iter()
        .rev()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}
fn rect(s: &Sections, source: &str, key: &str) -> Result<[i32; 4], MapError> {
    let raw = value(s, "map", key).ok_or_else(|| error(source, "Map", format!("missing {key}")))?;
    let fields: Vec<_> = raw.split(',').map(|v| v.trim().parse::<i32>()).collect();
    if fields.len() != 4 || fields.iter().any(Result::is_err) {
        return Err(error(source, "Map", format!("invalid {key}")));
    }
    let mut out = [0; 4];
    for (dst, v) in out.iter_mut().zip(fields) {
        *dst = v.map_err(|e| error(source, "Map", e.to_string()))?;
    }
    Ok(out)
}
fn pack(
    s: &Sections,
    source: &str,
    name: &str,
    lzo_pack: bool,
    required: bool,
) -> Result<Option<Vec<u8>>, MapError> {
    let Some(rows) = s.get(&name.to_ascii_lowercase()) else {
        return if required {
            Err(error(source, name, "missing section"))
        } else {
            Ok(None)
        };
    };
    // INI pack readers concatenate values in physical entry order; key spelling
    // and numbering do not determine the byte stream.
    let text: String = rows.iter().map(|(_, value)| value.as_str()).collect();
    let compressed = base64::base64_decode(&text).map_err(|e| error(source, name, e))?;
    let data = if lzo_pack {
        lzo::decompress_chunks(&compressed, MAX_ISO)
            .map_err(|e| error(source, name, e.to_string()))?
    } else {
        lcw::decompress_chunks(&compressed, GRID * GRID)
            .map_err(|e| error(source, name, e.to_string()))?
    };
    Ok(Some(data))
}
/// Parse a map already obtained from a loose file or archive source.
pub fn parse_native_map(source: &str, bytes: &[u8]) -> Result<NativeMap, MapError> {
    let sections = ini(bytes, source)?;
    let size = rect(&sections, source, "size")?;
    let local_size = rect(&sections, source, "localsize")?;
    if size[2] <= 0 || size[3] <= 0 || size[2].checked_add(size[3]).is_none_or(|v| v > 512) {
        return Err(error(source, "Map", "unsupported map dimensions"));
    }
    let header = MapHeader {
        theater: value(&sections, "map", "theater")
            .ok_or_else(|| error(source, "Map", "missing theater"))?
            .to_owned(),
        size,
        local_size,
    };
    let bytes = pack(&sections, source, "IsoMapPack5", true, true)?
        .ok_or_else(|| error(source, "IsoMapPack5", "missing data"))?;
    let mut cells = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        if bytes.len() - pos < 4 {
            return Err(error(source, "IsoMapPack5", "truncated coordinate"));
        }
        let x = i16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
        let y = i16::from_le_bytes([bytes[pos + 2], bytes[pos + 3]]);
        if x == 0 && y == 0 {
            break;
        }
        if bytes.len() - pos < 11 {
            return Err(error(source, "IsoMapPack5", "truncated cell"));
        }
        let c = CellCoord {
            x: i32::from(x),
            y: i32::from(y),
        };
        if !(0..512).contains(&c.x) || !(0..512).contains(&c.y) {
            return Err(MapError::new(
                source,
                "IsoMapPack5",
                Some(c),
                "coordinate outside retail grid",
            ));
        }
        cells.push(IsoCell {
            coord: c,
            tile: i32::from_le_bytes([
                bytes[pos + 4],
                bytes[pos + 5],
                bytes[pos + 6],
                bytes[pos + 7],
            ]),
            subtile: bytes[pos + 8],
            height: bytes[pos + 9],
        });
        pos += 11;
    }
    let overlay = pack(&sections, source, "OverlayPack", false, false)?;
    let overlay_data = pack(&sections, source, "OverlayDataPack", false, false)?;
    for (section, data) in [
        ("OverlayPack", &overlay),
        ("OverlayDataPack", &overlay_data),
    ] {
        if data.as_ref().is_some_and(|v| v.len() != GRID * GRID) {
            return Err(error(
                source,
                section,
                "decoded overlay pack must contain exactly 512 x 512 bytes",
            ));
        }
    }
    let radix = if value(&sections, "basic", "newiniformat")
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(0)
        < 4
    {
        128
    } else {
        1000
    };
    let mut terrain = Vec::new();
    if let Some(rows) = sections.get("terrain") {
        for (key, v) in rows {
            let n = key
                .parse::<i32>()
                .map_err(|_| error(source, "Terrain", "invalid position"))?;
            terrain.push((
                CellCoord {
                    x: n % radix,
                    y: n / radix,
                },
                v.clone(),
            ));
        }
    }
    Ok(NativeMap {
        header,
        cells,
        overlay,
        overlay_data,
        terrain,
    })
}
/// Read a named map from any archive source.
pub fn read_native_map(source: &impl ArchiveSource, name: &str) -> Result<NativeMap, MapError> {
    let bytes = source
        .read(name, MAX_MAP)
        .map_err(|e| error(name, "source", e.to_string()))?
        .ok_or_else(|| error(name, "source", "not found"))?;
    parse_native_map(name, &bytes)
}

/// Read an explicitly named map entry from a MIX in a local asset directory.
pub fn read_retail_native_map(
    asset_dir: impl AsRef<Path>,
    mix_name: &str,
    entry_name: &str,
) -> Result<NativeMap, MapError> {
    let directory =
        DirectorySource::open(asset_dir).map_err(|e| error(mix_name, "source", e.to_string()))?;
    let bytes = directory
        .read(mix_name, 1024 * 1024 * 1024)
        .map_err(|e| error(mix_name, "source", e.to_string()))?
        .ok_or_else(|| error(mix_name, "source", "archive not found"))?;
    let archive =
        MixArchive::from_shared(bytes).map_err(|e| error(mix_name, "source", e.to_string()))?;
    read_native_map(&archive, entry_name)
}
