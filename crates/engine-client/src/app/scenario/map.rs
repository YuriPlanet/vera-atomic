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

const THEATER: &str = include_str!("../../../scenarios/skirmish-pack/testing/theater.ini");
const HEADERS: &str = include_str!("../../../scenarios/skirmish-pack/testing/theater-headers.txt");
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
fn options(scene: &SceneFile, retain: bool) -> ProjectionOptions {
    let mut options = scene
        .retail()
        .map_or_else(ProjectionOptions::default, |config| config.projection());
    options.retain_outside_playable = retain;
    options
}

fn outside_configuration(
    map: &LoadedMap,
    scene: Option<&SceneFile>,
    rules: Option<&crate::app::session::RuleLayerFile>,
) -> Result<Option<Vec<engine_map::CellCoord>>, Box<dyn Error>> {
    outside_configuration_with_force(map, scene, rules, false)
}

fn outside_configuration_with_force(
    map: &LoadedMap,
    scene: Option<&SceneFile>,
    rules: Option<&crate::app::session::RuleLayerFile>,
    force: bool,
) -> Result<Option<Vec<engine_map::CellCoord>>, Box<dyn Error>> {
    use crate::app::session::{RetailPlan, compile_scenario_rules};
    let plan = scene
        .filter(|scene| scene.retail().is_some())
        .map(|scene| RetailPlan::new(map, scene))
        .transpose()?;
    let compiled = compile_scenario_rules(rules)?;
    if !force && compiled.rules.pathfinding.outside_playable_tag.is_none() {
        return Ok(None);
    }
    let cells = plan
        .as_ref()
        .map(|plan| plan.outside_structure_cells(&compiled.rules, &compiled.symbols, None))
        .transpose()?
        .unwrap_or_default();
    Ok(Some(cells))
}

/// Load once, then retain external authored cells when requested by rules.
pub fn load_scenario_map_for_rules(
    map_path: &Path,
    asset_root: Option<&Path>,
    scene: &SceneFile,
    rules: Option<&crate::app::session::RuleLayerFile>,
) -> Result<LoadedMap, Box<dyn Error>> {
    let initial = load_scenario_map(map_path, asset_root, scene)?;
    if let Some(cells) = outside_configuration(&initial, Some(scene), rules)? {
        load_scenario_map_with_retention(map_path, asset_root, scene, Some(cells))
    } else {
        Ok(initial)
    }
}

pub fn load_scenario_map_with_art_for_rules(
    map_path: &Path,
    asset_root: &Path,
    scene: &SceneFile,
    rules: Option<&crate::app::session::RuleLayerFile>,
) -> Result<(LoadedMap, RetailArt), Box<dyn Error>> {
    let (initial, art) = load_scenario_map_with_art(map_path, asset_root, scene)?;
    if let Some(cells) = outside_configuration(&initial, Some(scene), rules)? {
        Ok((
            load_scenario_map_with_retention(map_path, Some(asset_root), scene, Some(cells))?,
            art,
        ))
    } else {
        Ok((initial, art))
    }
}
/// Import a retail MIX map with rule-driven outside terrain retention.
pub fn load_retail_map_for_rules(
    root: &Path,
    archive: &str,
    entry: &str,
    scene: Option<&SceneFile>,
    rules: Option<&crate::app::session::RuleLayerFile>,
) -> Result<LoadedMap, Box<dyn Error>> {
    let mut options = scene
        .and_then(SceneFile::retail)
        .map_or_else(ProjectionOptions::default, |config| config.projection());
    let initial = retail::load_retail_scene_map(root, archive, entry, &options)?;
    if let Some(cells) = outside_configuration(&initial, scene, rules)? {
        options.retain_outside_playable = true;
        options.outside_structure_cells = cells;
        Ok(retail::load_retail_scene_map(
            root, archive, entry, &options,
        )?)
    } else {
        Ok(initial)
    }
}
pub fn load_retail_map_with_art_for_rules(
    root: &Path,
    archive: &str,
    entry: &str,
    scene: Option<&SceneFile>,
    rules: Option<&crate::app::session::RuleLayerFile>,
) -> Result<(LoadedMap, RetailArt), Box<dyn Error>> {
    let mut options = scene
        .and_then(SceneFile::retail)
        .map_or_else(ProjectionOptions::default, |config| config.projection());
    let (initial, art) = retail::load_retail_scene_map_with_art(root, archive, entry, &options)?;
    if let Some(cells) = outside_configuration(&initial, scene, rules)? {
        options.retain_outside_playable = true;
        options.outside_structure_cells = cells;
        Ok((
            retail::load_retail_scene_map(root, archive, entry, &options)?,
            art,
        ))
    } else {
        Ok((initial, art))
    }
}

/// Select a replay map by its recorded identity without adding replay metadata.
fn replay_projection(
    initial: LoadedMap,
    expected: Option<u64>,
    retain: impl FnOnce(&LoadedMap) -> Result<LoadedMap, Box<dyn Error>>,
) -> LoadedMap {
    if let Some(expected) = expected
        && initial.map.fingerprint() != expected
        && !initial.map.retains_outside_playable()
        && let Ok(candidate) = retain(&initial)
        && candidate.map.fingerprint() == expected
    {
        return candidate;
    }
    initial
}

pub(crate) fn load_scenario_map_for_replay(
    map_path: &Path,
    asset_root: Option<&Path>,
    scene: &SceneFile,
    rules: Option<&crate::app::session::RuleLayerFile>,
    expected: Option<u64>,
) -> Result<LoadedMap, Box<dyn Error>> {
    let initial = load_scenario_map_for_rules(map_path, asset_root, scene, rules)?;
    Ok(replay_projection(initial, expected, |map| {
        let cells = outside_configuration_with_force(map, Some(scene), rules, true)?
            .expect("forced retention");
        load_scenario_map_with_retention(map_path, asset_root, scene, Some(cells))
    }))
}

pub(crate) fn load_retail_map_for_replay(
    root: &Path,
    archive: &str,
    entry: &str,
    scene: Option<&SceneFile>,
    rules: Option<&crate::app::session::RuleLayerFile>,
    expected: Option<u64>,
) -> Result<LoadedMap, Box<dyn Error>> {
    let initial = load_retail_map_for_rules(root, archive, entry, scene, rules)?;
    Ok(replay_projection(initial, expected, |map| {
        let cells =
            outside_configuration_with_force(map, scene, rules, true)?.expect("forced retention");
        let mut options = scene
            .and_then(SceneFile::retail)
            .map_or_else(ProjectionOptions::default, |config| config.projection());
        options.retain_outside_playable = true;
        options.outside_structure_cells = cells;
        Ok(retail::load_retail_scene_map(
            root, archive, entry, &options,
        )?)
    }))
}

/// Without assets, the synthetic theater accepts only its known tile metadata.
pub fn load_scenario_map(
    map_path: &Path,
    asset_root: Option<&Path>,
    scene: &SceneFile,
) -> Result<LoadedMap, Box<dyn Error>> {
    load_scenario_map_with_retention(map_path, asset_root, scene, None)
}
fn load_scenario_map_with_retention(
    map_path: &Path,
    asset_root: Option<&Path>,
    scene: &SceneFile,
    outside_structure_cells: Option<Vec<engine_map::CellCoord>>,
) -> Result<LoadedMap, Box<dyn Error>> {
    let bytes = read_map(map_path)?;
    let name = map_path.to_string_lossy();
    let mut options = options(scene, outside_structure_cells.is_some());
    options.outside_structure_cells = outside_structure_cells.unwrap_or_default();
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
        &options(scene, false),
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
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
        let scene = SceneFile::read(&dir.join("scene.ini")).unwrap();
        (dir.join("scenario.map"), scene)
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
    fn retail_synthetic_and_retail_scenario_terrain_are_identical() {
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

#[cfg(test)]
mod outside_tests {
    use super::*;
    use crate::app::session::RuleLayerFile;
    use engine_map::CellCoord;

    #[test]
    fn rule_layer_enables_authored_outside_terrain_on_scenario_load() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/outside-playable.map");
        let scene = SceneFile::parse("scene.ini", "[House:0]\nSide=0\nAlliance=0\n").unwrap();
        let layer = RuleLayerFile::new(
            "rules.ini".into(),
            "[Tag:PermitOutside]\n[Pathfinding]\nOutsidePlayableTag=PermitOutside\n".into(),
        );
        let ordinary = load_scenario_map_for_rules(&path, None, &scene, None).unwrap();
        let extended = load_scenario_map_for_rules(&path, None, &scene, Some(&layer)).unwrap();
        let outside = CellCoord { x: 1, y: 1 };
        assert_eq!(ordinary.map.is_playable(outside), None);
        assert!(!ordinary.map.retains_outside_playable());
        assert_eq!(extended.map.is_playable(outside), Some(false));
        assert!(extended.map.retains_outside_playable());
        assert_eq!(
            ordinary.map.playable_bounds(),
            extended.map.playable_bounds()
        );
        assert_eq!(extended.map.is_playable(CellCoord { x: 2, y: 1 }), None);
        assert_eq!(
            ordinary
                .visuals
                .cells
                .iter()
                .map(|c| c.coord)
                .collect::<Vec<_>>(),
            extended
                .visuals
                .cells
                .iter()
                .map(|c| c.coord)
                .collect::<Vec<_>>()
        );
        let host = crate::session::SessionHost::new(
            extended.map.clone(),
            engine_schema::compile_ini("rules.ini", "").unwrap(),
            vec![engine_sim::HouseSetup {
                side: 0,
                alliance: 0,
            }],
            vec![],
        )
        .unwrap();
        assert!(
            !host
                .terrain()
                .cells
                .iter()
                .any(|cell| (cell.x, cell.y) == (1, 1))
        );
    }

    #[test]
    fn mapped_structure_uses_compiled_template_footprint() {
        use engine_map::{
            StaticMap, TerrainCell,
            native::{MapHeader, StructureRecord},
            retail::{RetailObjects, TerrainVisuals},
        };
        let scene = SceneFile::parse("scene.ini", "[Retail]\nNeutralHouse=1\nNeutralTemplate=Marker\nOreResource=Ore\nGemResource=Gems\nOreAmount=1\nGemAmount=1\nOreOverlays=TIB01\nGemOverlays=GEM01\n[RetailStructure:BUILDING]\nTemplate=Building\n[RetailOwner:Neutral]\nHouse=1\n[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=0\nAlliance=1\n").unwrap();
        let layer = RuleLayerFile::new("rules.ini".into(), "[Tag:PermitOutside]\n[Pathfinding]\nOutsidePlayableTag=PermitOutside\n[Entity:Marker]\nBlueprint=yes\nFootprint=Rect(1,1)\nEvents=Neutralize\n[Event:Neutralize]\nEvent=OnSpawn\nEffect=Eff_DefeatHouse(OwnerHouse),Eff_DestroyEntity(Self)\n[Entity:Building]\nFootprint=Rect(2,1)\n[TileResource:Ore]\nCapacity=10\nInterval=10\n[TileResource:Gems]\nCapacity=10\nInterval=10\n".into());
        let map = StaticMap::from_cells(vec![(
            CellCoord { x: 10, y: 10 },
            TerrainCell {
                ramp: 0,
                height: 0,
                blocked: false,
                edges: 15,
                land_type: 0,
            },
        )])
        .unwrap();
        let loaded = LoadedMap {
            lighting: None,
            map,
            header: MapHeader {
                theater: "TEMPERATE".into(),
                size: [0, 0, 20, 20],
                local_size: [0, 0, 20, 20],
            },
            visuals: TerrainVisuals {
                theater: Theater::from_ini("theater", b"", "tem").unwrap(),
                cells: vec![],
            },
            objects: RetailObjects {
                structures: vec![StructureRecord {
                    key: "0".into(),
                    owner: "Neutral".into(),
                    type_id: "BUILDING".into(),
                    health: 256,
                    cell: CellCoord { x: 1, y: 1 },
                    facing: 0,
                }],
                ..RetailObjects::default()
            },
        };
        assert_eq!(
            outside_configuration(&loaded, Some(&scene), Some(&layer))
                .unwrap()
                .unwrap(),
            vec![CellCoord { x: 1, y: 1 }, CellCoord { x: 2, y: 1 }]
        );
        let plan = crate::app::session::RetailPlan::new(&loaded, &scene).unwrap();
        let terrain = |blocked| TerrainCell {
            ramp: 0,
            height: 0,
            blocked,
            edges: 15,
            land_type: 0,
        };
        let marked = StaticMap::from_cells_with_playability(vec![
            (CellCoord { x: 1, y: 1 }, terrain(true), false),
            (CellCoord { x: 2, y: 1 }, terrain(true), false),
            (CellCoord { x: 3, y: 1 }, terrain(false), false),
        ])
        .unwrap()
        .with_clipped_structure_only(&[CellCoord { x: 1, y: 1 }]);
        let cells = |width| {
            let input = RuleLayerFile::new(
                "footprint.ini".into(),
                format!("[Entity:Building]\nFootprint=Rect({width},1)\n"),
            );
            let compiled = crate::app::session::compile_scenario_rules(Some(&input)).unwrap();
            plan.outside_structure_cells(&compiled.rules, &compiled.symbols, Some(&marked))
                .unwrap()
        };
        // Cell (2,1) is blocked by terrain regardless of the structure footprint.
        assert_eq!(cells(1), cells(2));
        assert_eq!(cells(2), vec![CellCoord { x: 1, y: 1 }]);
        assert_eq!(
            cells(3),
            vec![CellCoord { x: 1, y: 1 }, CellCoord { x: 3, y: 1 }]
        );
    }
}

#[cfg(test)]
mod outside_edge_tests {
    use super::*;
    use crate::app::session::{RuleLayerFile, ScenarioSession};
    use engine_map::CellCoord;

    // Two outside authored cells: (26,10) adjoins the inside anchor (25,10),
    // while (1,1) carries an outside-anchored structure.
    pub(super) const MAP: &str = "[Map]\nTheater=NEWURBAN\nSize=0,0,20,20\nLocalSize=0,0,20,20\n[Basic]\nNewINIFormat=4\n[IsoMapPack5]\n1=MAAsAD0OAA4A/////wAAAA0ADgD/////AAAAGgAKAP////8AAAABAAEA/////wAAABEAAA==\n[Structures]\n0=Neutral,BUILDING,256,25,10,64\n1=Neutral,BUILDING,256,1,1,64\n";
    pub(super) const SCENE: &str = "[Retail]\nNeutralHouse=1\nNeutralTemplate=Marker\nOreResource=Ore\nGemResource=Gems\nOreAmount=1\nGemAmount=1\nOreOverlays=TIB01\nGemOverlays=GEM01\n[RetailStructure:BUILDING]\nTemplate=Building\n[RetailOwner:Neutral]\nHouse=1\n[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=0\nAlliance=1\n[Spawn:Scout]\nTemplate=Scout\nHouse=0\nCell=11,15\n";
    pub(super) const RULES: &str = "[Tag:PermitOutside]\n[Pathfinding]\nOutsidePlayableTag=PermitOutside\n[Entity:Marker]\nBlueprint=yes\nFootprint=Rect(1,1)\nEvents=Neutralize\n[Event:Neutralize]\nEvent=OnSpawn\nEffect=Eff_DefeatHouse(OwnerHouse),Eff_DestroyEntity(Self)\n[Entity:Building]\nFootprint=Rect(2,1)\nVitality.MaxHP=200\n[Entity:Scout]\nTags=PermitOutside\n[TileResource:Ore]\nCapacity=10\nInterval=10\n[TileResource:Gems]\nCapacity=10\nInterval=10\n";

    #[test]
    fn native_inside_anchor_spawns_across_edge_without_static_self_blocking() {
        let source = Synthetic::new().unwrap();
        let scene = SceneFile::parse("scene.ini", SCENE).unwrap();
        let layer = RuleLayerFile::new("rules.ini".into(), RULES.into());
        let initial = engine_map::retail::project_scenario_map(
            "edge.ini",
            MAP.as_bytes(),
            &source,
            &ProjectionOptions::default(),
        )
        .unwrap();
        let inside = CellCoord { x: 25, y: 10 };
        let edge = CellCoord { x: 26, y: 10 };
        let outside = CellCoord { x: 1, y: 1 };
        // In explicit-cell imports, a missing interior tile is still inside
        // LocalSize and must not turn its structure into an outside blocker.
        let sparse =
            engine_map::retail::project_map("sparse.ini", MAP.as_bytes(), &source).unwrap();
        assert_eq!(sparse.map.is_playable(inside), None);
        assert!(sparse.playable_area_contains(inside));
        assert!(
            !outside_configuration(&sparse, Some(&scene), Some(&layer))
                .unwrap()
                .unwrap()
                .contains(&edge)
        );
        assert_eq!(initial.map.is_playable(inside), Some(true));
        assert!(initial.map.cell(edge).is_none());
        assert!(!initial.playable_area_contains(edge));
        let outside_cells = outside_configuration(&initial, Some(&scene), Some(&layer))
            .unwrap()
            .unwrap();
        assert!(outside_cells.contains(&outside));
        assert!(
            !outside_cells.contains(&edge),
            "inside anchor is handled by its live entity"
        );
        let options = ProjectionOptions {
            retain_outside_playable: true,
            outside_structure_cells: outside_cells,
            ..ProjectionOptions::default()
        };
        let retained = || {
            engine_map::retail::project_scenario_map("edge.ini", MAP.as_bytes(), &source, &options)
                .unwrap()
        };
        let map = retained();
        assert_eq!(map.map.is_playable(edge), Some(false));
        assert!(!map.map.cell(edge).unwrap().blocked);
        assert!(map.map.cell(outside).unwrap().blocked);
        let session = ScenarioSession::from_retail_scene(map, Some(&layer), &scene).unwrap();
        let template = session.host.symbols().template("Building").unwrap();
        let buildings = session
            .host
            .sim()
            .entities()
            .filter(|&id| session.host.sim().template(id) == Some(template))
            .collect::<Vec<_>>();
        assert_eq!(
            buildings.len(),
            1,
            "outside structure must not become a live entity"
        );
        assert_eq!(
            session
                .host
                .sim()
                .position(buildings[0])
                .unwrap()
                .cell_floor(),
            inside
        );
        let occupied_scene = SceneFile::parse(
            "occupied.ini",
            &format!("{SCENE}[Spawn:Conflict]\nTemplate=Scout\nHouse=0\nCell=26,10\n"),
        )
        .unwrap();
        let without_inside = MAP.replace("0=Neutral,BUILDING,256,25,10,64\n", "");
        let control = engine_map::retail::project_scenario_map(
            "control.ini",
            without_inside.as_bytes(),
            &source,
            &options,
        )
        .unwrap();
        assert!(
            ScenarioSession::from_retail_scene(control, Some(&layer), &occupied_scene).is_ok(),
            "tagged unit must be admitted when no live building owns the cell"
        );
        assert!(
            ScenarioSession::from_retail_scene(retained(), Some(&layer), &occupied_scene).is_err(),
            "the live building must own its entire footprint"
        );
    }

    #[test]
    fn native_outside_anchor_blocks_its_entire_authored_footprint() {
        let source = Synthetic::new().unwrap();
        let scene = SceneFile::parse("scene.ini", SCENE).unwrap();
        let layer = RuleLayerFile::new("rules.ini".into(), RULES.into());
        let input = MAP
            .replace(
                "MAAsAD0OAA4A/////wAAAA0ADgD/////AAAAGgAKAP////8AAAABAAEA/////wAAABEAAA==",
                "MAAsAD0OAA4A/////wAAAA0ADgD/////AAAACwANAP////8AAAABAAEA/////wAAABEAAA==",
            )
            .replace(
                "0=Neutral,BUILDING,256,25,10,64",
                "0=Neutral,BUILDING,256,11,13,64",
            )
            .replace("1=Neutral,BUILDING,256,1,1,64\n", "");
        let default = engine_map::retail::project_scenario_map(
            "reverse.ini",
            input.as_bytes(),
            &source,
            &ProjectionOptions::default(),
        )
        .unwrap();
        let outside = CellCoord { x: 11, y: 13 };
        let inside = CellCoord { x: 12, y: 13 };
        assert_eq!(default.map.is_playable(outside), None);
        assert_eq!(default.map.is_playable(inside), Some(true));
        assert!(!default.map.cell(inside).unwrap().blocked);
        let footprint = outside_configuration(&default, Some(&scene), Some(&layer))
            .unwrap()
            .unwrap();
        assert!(footprint.contains(&outside) && footprint.contains(&inside));
        let disabled = engine_map::retail::project_scenario_map(
            "reverse.ini",
            input.as_bytes(),
            &source,
            &ProjectionOptions {
                outside_structure_cells: footprint.clone(),
                ..ProjectionOptions::default()
            },
        )
        .unwrap();
        assert_eq!(default.map.fingerprint(), disabled.map.fingerprint());
        assert_eq!(default.visuals.cells, disabled.visuals.cells);
        let options = ProjectionOptions {
            retain_outside_playable: true,
            outside_structure_cells: footprint,
            ..ProjectionOptions::default()
        };
        let retained = engine_map::retail::project_scenario_map(
            "reverse.ini",
            input.as_bytes(),
            &source,
            &options,
        )
        .unwrap();
        assert_eq!(retained.map.is_playable(outside), Some(false));
        assert_eq!(retained.map.is_playable(inside), Some(true));
        assert!(retained.map.cell(outside).unwrap().blocked);
        assert!(retained.map.cell(inside).unwrap().blocked);
        assert!(retained.map.clipped_structure_only(outside));
        assert!(retained.map.clipped_structure_only(inside));
        assert_eq!(default.visuals.cells, retained.visuals.cells);
        assert_eq!(
            default.map.playable_bounds(),
            retained.map.playable_bounds()
        );
        let session = ScenarioSession::from_retail_scene(retained, Some(&layer), &scene).unwrap();
        let building = session.host.symbols().template("Building").unwrap();
        assert!(
            session
                .host
                .sim()
                .entities()
                .all(|id| session.host.sim().template(id) != Some(building)),
            "clipped structure must not become an entity"
        );
    }
}

#[cfg(test)]
mod replay_tests;
