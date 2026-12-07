// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Scenario-specific map projection with optional retail rendering assets.
use super::scene::SceneFile;
use crate::app::retail::{self, RetailArt};
use engine_assets::{ArchiveSource, AssetError, SharedBytes};
use engine_map::{
    retail::{LoadedMap, ProjectionOptions},
    theater::Theater,
};
use std::{collections::BTreeMap, error::Error, io, path::Path, sync::Arc};

const THEATER: &str = include_str!("../../../scenarios/yr-sandbox/theater.ini");
const HEADERS: &str = include_str!("../../../scenarios/yr-sandbox/theater-headers.txt");
const RULES: &str = "[Clear]\n[Ice]\n[Tunnel]\n[Railroad]\n[Rock]\n[Water]\n[Beach]\nTrack=0\n[Road]\n[Rough]\n[Tiberium]\n[Wall]\n";

fn read_map(path: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 16 * 1024 * 1024 {
        return Err(io::Error::other("map exceeds size limit").into());
    }
    Ok(bytes)
}
fn options(scene: &SceneFile) -> ProjectionOptions {
    scene
        .retail()
        .map_or_else(ProjectionOptions::default, |config| config.projection())
}
/// Without assets, the synthetic theater accepts only its known tile metadata.
pub fn load_scenario_map(
    map_path: &Path,
    asset_root: Option<&Path>,
    scene: &SceneFile,
) -> Result<LoadedMap, Box<dyn Error>> {
    let bytes = read_map(map_path)?;
    let name = map_path.to_string_lossy();
    let options = options(scene);
    if let Some(root) = asset_root {
        return Ok(retail::load_scenario_bytes(root, &name, &bytes, &options)?);
    }
    let parsed = engine_map::native::parse_native_map(&name, &bytes)?;
    if !parsed.header.theater.eq_ignore_ascii_case("NEWURBAN")
        || !parsed.terrain.is_empty()
        || !parsed.structures.is_empty()
        || parsed
            .overlay
            .as_ref()
            .is_some_and(|data| data.iter().any(|&v| v != 255))
    {
        return Err(io::Error::other(
            "synthetic theater requires NEWURBAN with no terrain objects, structures or overlays",
        )
        .into());
    }
    let synthetic = Synthetic::new()?;
    let theater = Theater::from_ini("synthetic NEWURBAN", THEATER.as_bytes(), "ubn")?;
    let mut counts = BTreeMap::new();
    for cell in &parsed.cells {
        let id = theater.translate(cell.tile)?;
        if id < 0 || id == 65535 {
            continue;
        }
        let headers = match counts.entry(id) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(theater.read_subtiles(&synthetic, id as usize)?)
            }
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
        };
        if usize::from(cell.subtile) >= headers.len() {
            return Err(io::Error::other(format!(
                "missing synthetic metadata for tile {id} subtile {}",
                cell.subtile
            ))
            .into());
        }
    }
    Ok(engine_map::retail::project_scenario_map(
        &name, &bytes, &synthetic, &options,
    )?)
}
pub fn load_scenario_map_with_art(
    map_path: &Path,
    asset_root: &Path,
    scene: &SceneFile,
) -> Result<(LoadedMap, RetailArt), Box<dyn Error>> {
    let bytes = read_map(map_path)?;
    Ok(retail::load_scenario_bytes_with_art(
        asset_root,
        &map_path.to_string_lossy(),
        &bytes,
        &options(scene),
    )?)
}

/// Encodes only per-subtile land and slope header bytes, with no image planes.
struct Synthetic(BTreeMap<String, SharedBytes>);
impl Synthetic {
    fn new() -> Result<Self, Box<dyn Error>> {
        let theater = Theater::from_ini("synthetic NEWURBAN", THEATER.as_bytes(), "ubn")?;
        let mut entries = BTreeMap::new();
        entries.insert(
            "urbannmd.ini".into(),
            SharedBytes::from(Arc::<[u8]>::from(THEATER.as_bytes())),
        );
        entries.insert(
            "rulesmd.ini".into(),
            SharedBytes::from(Arc::<[u8]>::from(RULES.as_bytes())),
        );
        for line in HEADERS
            .lines()
            .filter(|line| !line.starts_with(';') && !line.is_empty())
        {
            let (id, fields) = line
                .split_once('=')
                .ok_or_else(|| io::Error::other("bad synthetic header row"))?;
            let id: usize = id.parse()?;
            let name = theater
                .filename(id)
                .ok_or_else(|| io::Error::other("bad synthetic tile index"))?;
            if fields.len() % 4 != 0 || fields.len() / 4 > 255 {
                return Err(io::Error::other("bad synthetic subtile count").into());
            }
            let count = fields.len() / 4;
            let mut data = vec![0; 16 + 4 * count + 52 * count];
            data[0..4].copy_from_slice(&(count as u32).to_le_bytes());
            data[4..8].copy_from_slice(&1u32.to_le_bytes());
            for (i, chunk) in fields.as_bytes().as_chunks::<4>().0.iter().enumerate() {
                if chunk == b"----" {
                    continue;
                }
                let raw = std::str::from_utf8(chunk)?;
                let offset = 16 + 4 * count + 52 * i;
                data[16 + 4 * i..20 + 4 * i].copy_from_slice(&(offset as u32).to_le_bytes());
                data[offset + 41] = u8::from_str_radix(&raw[..2], 16)?;
                data[offset + 42] = u8::from_str_radix(&raw[2..], 16)?;
            }
            entries.insert(
                name.to_ascii_lowercase(),
                SharedBytes::from(Arc::<[u8]>::from(data)),
            );
        }
        Ok(Self(entries))
    }
}
impl ArchiveSource for Synthetic {
    fn read(&self, name: &str, max: usize) -> Result<Option<SharedBytes>, AssetError> {
        let value = self.0.get(&name.to_ascii_lowercase()).cloned();
        if let Some(bytes) = &value
            && bytes.len() > max
        {
            return Err(AssetError::ReadLimitExceeded {
                maximum: max,
                actual: bytes.len() as u64,
            });
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::CellCoord;

    fn paths() -> (std::path::PathBuf, SceneFile) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/yr-sandbox");
        let scene = SceneFile::read(&dir.join("scene.ini")).unwrap();
        (dir.join("yrsandbox.map"), scene)
    }
    #[test]
    fn bundled_scenario_materializes_sparse_ground_and_retains_authored_cells() {
        let (path, scene) = paths();
        let map = load_scenario_map(&path, None, &scene).unwrap();
        for (x, y) in [(29, 127), (109, 202), (116, 38), (204, 122)] {
            assert!(
                map.map
                    .cell(CellCoord { x, y })
                    .is_some_and(|v| v.allows_surface(1)),
                "waypoint {x},{y}"
            );
        }
        let raw =
            engine_map::native::parse_native_map("map", &std::fs::read(path).unwrap()).unwrap();
        let authored = raw
            .cells
            .iter()
            .find(|v| map.map.cell(v.coord).is_some())
            .unwrap();
        assert_eq!(
            map.map.cell(authored.coord).unwrap().height,
            i16::from(authored.height as i8)
        );
        assert!(map.map.cells().count() > raw.cells.len());
    }
    #[test]
    #[ignore = "requires VERA_ASSET_ROOT with local YR assets"]
    fn synthetic_and_retail_scenario_terrain_are_identical() {
        let (path, scene) = paths();
        let root = std::env::var_os("VERA_ASSET_ROOT").unwrap();
        let headless = load_scenario_map(&path, None, &scene).unwrap();
        let retail = load_scenario_map(&path, Some(Path::new(&root)), &scene).unwrap();
        let difference = headless
            .map
            .cells()
            .find(|(coord, cell)| retail.map.cell(*coord) != Some(*cell));
        assert!(
            difference.is_none(),
            "first differing cell: {difference:?}, retail={:?}",
            difference.and_then(|(coord, _)| retail.map.cell(coord))
        );
        assert_eq!(headless.map.fingerprint(), retail.map.fingerprint());
    }
}
