// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_assets::{AssetError, SharedBytes};
use std::{cell::RefCell, sync::Arc};

mod shore;

const MAP: &str = "[Map]\nTheater=TEMPERATE\nSize=0,0,20,20\nLocalSize=0,0,20,20\n\
[IsoMapPack5]\n1=MAAsAD0OAA4A/////wcAAA0ADgACAAAAAQAADAAOAAIAAAACAAABAAEADycAAAAAABEAAA==\n";
// Physical record order: (14,14,-1,7), (13,14,2,1), (12,14,2,2),
// (1,1,9999,0); the last cell is outside the playable field.
const THEATER: &str = "[General]\nClearTile=1\n\
[TileSet0000]\nTilesInSet=3\nLastTilesInSet=2\nFileName=tile\n\
[TileSet0001]\nTilesInSet=2\nFileName=second\n";

fn tmp(slots: &[Option<u8>]) -> Vec<u8> {
    let mut bytes = vec![0; 16 + 4 * slots.len()];
    bytes[0..4].copy_from_slice(&(slots.len() as u32).to_le_bytes());
    bytes[4..8].copy_from_slice(&1_u32.to_le_bytes());
    bytes[8..12].copy_from_slice(&60_u32.to_le_bytes());
    bytes[12..16].copy_from_slice(&30_u32.to_le_bytes());
    for (i, ramp) in slots.iter().enumerate() {
        if let Some(ramp) = ramp {
            let offset = bytes.len();
            bytes[16 + 4 * i..20 + 4 * i].copy_from_slice(&(offset as u32).to_le_bytes());
            bytes.resize(offset + 52, 0);
            bytes[offset + 42] = *ramp;
        }
    }
    bytes
}

struct Source {
    files: BTreeMap<String, Arc<[u8]>>,
    reads: RefCell<Vec<String>>,
}
impl Source {
    fn new() -> Self {
        let files = [
            ("temperatmd.ini", THEATER.as_bytes().to_vec()),
            ("rulesmd.ini", b"[Clear]\nTrack=1\n".to_vec()),
            ("tile02.tem", tmp(&[Some(0)])),
            ("second01.tem", tmp(&[Some(0), None, Some(3)])),
        ]
        .into_iter()
        .map(|(name, bytes)| (name.to_owned(), Arc::<[u8]>::from(bytes)))
        .collect();
        Self {
            files,
            reads: RefCell::new(Vec::new()),
        }
    }
}
impl ArchiveSource for Source {
    fn read(&self, name: &str, max: usize) -> Result<Option<SharedBytes>, AssetError> {
        self.reads.borrow_mut().push(name.to_owned());
        Ok(self
            .files
            .get(&name.to_ascii_lowercase())
            .filter(|bytes| bytes.len() <= max)
            .cloned()
            .map(SharedBytes::from))
    }
}

#[test]
fn lat_changes_only_visual_tiles_and_preserves_all_static_cells() {
    let baseline = Source::new();
    let transformed = Source::new();
    let ini = format!(
        "{}[TileSet0002]\nTilesInSet=16\nFileName=lat\n",
        THEATER.replace("ClearTile=1", "ClearTile=1\nRoughTile=1\nRoughLAT=2")
    );
    let mut transformed = transformed;
    transformed
        .files
        .insert("temperatmd.ini".into(), Arc::from(ini.into_bytes()));
    for index in 1..=16 {
        transformed.files.insert(
            format!("lat{index:02}.tem"),
            Arc::from(tmp(&[Some(0), None, Some(3)])),
        );
    }
    let original = project_map("baseline", MAP.as_bytes(), &baseline).unwrap();
    let result = project_map("lat", MAP.as_bytes(), &transformed).unwrap();
    assert_eq!(
        original.map.cells().collect::<Vec<_>>(),
        result.map.cells().collect::<Vec<_>>()
    );
    assert_ne!(original.visuals.cells, result.visuals.cells);
    assert_eq!(
        original
            .visuals
            .cells
            .iter()
            .map(|cell| (cell.coord, cell.subtile, cell.ramp))
            .collect::<Vec<_>>(),
        result
            .visuals
            .cells
            .iter()
            .map(|cell| (cell.coord, cell.subtile, cell.ramp))
            .collect::<Vec<_>>()
    );
}

#[test]
fn lat_ignores_retained_outside_neighbors_and_reuses_projected_headers() {
    fn source(lat: bool) -> Source {
        let mut source = Source::new();
        source.files.insert(
            "second01.tem".into(),
            Arc::from(tmp(&[Some(0), Some(0), Some(3)])),
        );
        if lat {
            let ini = format!(
                "{}[TileSet0002]\nTilesInSet=16\nFileName=lat\n",
                THEATER.replace("ClearTile=1", "ClearTile=1\nRoughTile=1\nRoughLAT=2")
            );
            source
                .files
                .insert("temperatmd.ini".into(), Arc::from(ini.into_bytes()));
            for index in 1..=16 {
                source.files.insert(
                    format!("lat{index:02}.tem"),
                    Arc::from(tmp(&[Some(0), Some(0), Some(3)])),
                );
            }
        }
        source
    }
    // (12,14) is just outside this clipped playfield and neighbors (13,14).
    let data = MAP
        .replace("LocalSize=0,0,20,20", "LocalSize=0,3,20,17")
        .replace(
            "MAAsAD0OAA4A/////wcAAA0ADgACAAAAAQAADAAOAAIAAAACAAABAAEADycAAAAAABEAAA==",
            "MAAsAD0OAA4A/////wcAAA0ADgACAAAAAQAADAAOAAIAAAACAAABAAEA/////wAAABEAAA==",
        );
    for fill in [false, true] {
        let mut variants = Vec::new();
        for retain in [false, true] {
            let options = ProjectionOptions {
                retain_outside_playable: retain,
                ..ProjectionOptions::default()
            };
            let baseline_source = source(false);
            let lat_source = source(true);
            let project = |assets: &Source| {
                if fill {
                    project_scenario_map("fixture", data.as_bytes(), assets, &options)
                } else {
                    project_map_with_options("fixture", data.as_bytes(), assets, &options)
                }
            };
            let baseline = project(&baseline_source).unwrap();
            let transformed = project(&lat_source).unwrap();
            assert_eq!(baseline.map.fingerprint(), transformed.map.fingerprint());
            assert_eq!(
                baseline.map.cells().collect::<Vec<_>>(),
                transformed.map.cells().collect::<Vec<_>>()
            );
            let neighbor = CellCoord { x: 13, y: 14 };
            assert_ne!(
                baseline
                    .visuals
                    .cells
                    .iter()
                    .find(|c| c.coord == neighbor)
                    .unwrap()
                    .tile_index,
                transformed
                    .visuals
                    .cells
                    .iter()
                    .find(|c| c.coord == neighbor)
                    .unwrap()
                    .tile_index
            );
            assert_eq!(
                lat_source
                    .reads
                    .borrow()
                    .iter()
                    .filter(|name| name.as_str() == "second01.tem")
                    .count(),
                1
            );
            assert_eq!(
                transformed.map.is_playable(CellCoord { x: 12, y: 14 }),
                retain.then_some(false)
            );
            variants.push(transformed.visuals.cells);
        }
        assert_eq!(variants[0], variants[1]);
    }
}

#[test]
fn lat_missing_transition_asset_keeps_original_visual() {
    let baseline = Source::new();
    let mut transformed = Source::new();
    let ini = format!(
        "{}[TileSet0002]\nTilesInSet=16\nFileName=missing\n",
        THEATER.replace("ClearTile=1", "ClearTile=1\nRoughTile=1\nRoughLAT=2")
    );
    transformed
        .files
        .insert("temperatmd.ini".into(), Arc::from(ini.into_bytes()));
    let original = project_map("baseline", MAP.as_bytes(), &baseline).unwrap();
    let result = project_map("missing lat", MAP.as_bytes(), &transformed).unwrap();
    assert_eq!(original.visuals.cells, result.visuals.cells);
    assert_eq!(
        original.map.cells().collect::<Vec<_>>(),
        result.map.cells().collect::<Vec<_>>()
    );
}

#[test]
fn scenario_fill_preserves_explicit_ramp_and_legacy_projection() {
    let source = Source::new();
    let original = project_map("test", MAP.as_bytes(), &source).unwrap();
    let filled = project_scenario_map(
        "test",
        MAP.as_bytes(),
        &source,
        &ProjectionOptions::default(),
    )
    .unwrap();
    let authored = CellCoord { x: 12, y: 14 };
    let new_cell = CellCoord { x: 14, y: 13 };
    let before = original.map.cell(authored).unwrap();
    let after = filled.map.cell(authored).unwrap();
    assert_eq!(
        (before.height, before.blocked, before.land_type),
        (after.height, after.blocked, after.land_type)
    );
    assert_eq!(
        filled
            .visuals
            .cells
            .iter()
            .find(|v| v.coord == authored)
            .unwrap()
            .ramp,
        Some(3)
    );
    assert!(original.map.cell(new_cell).is_none());
    assert!(filled.map.cell(new_cell).is_some_and(|cell| !cell.blocked));
    let water = MAP.replace("Theater=TEMPERATE", "Theater=TEMPERATE\nFill=Water");
    assert!(
        project_scenario_map(
            "water",
            water.as_bytes(),
            &source,
            &ProjectionOptions::default()
        )
        .is_err()
    );
}

#[test]
fn visuals_share_projection_translation_fallback_ramps_and_clipping() {
    let source = Source::new();
    let loaded = project_map("synthetic.map", MAP.as_bytes(), &source).unwrap();
    let c = |x, y| CellCoord { x, y };
    assert_eq!(loaded.header.theater, "TEMPERATE");
    assert_eq!(loaded.visuals.theater.extension(), "tem");
    assert_eq!(
        loaded.visuals.theater.filename(3).as_deref(),
        Some("second01.tem")
    );
    assert_eq!(
        loaded.visuals.cells,
        vec![
            TerrainVisualCell {
                coord: c(12, 14),
                tile_index: 3,
                subtile: 2,
                ramp: Some(3)
            },
            TerrainVisualCell {
                coord: c(13, 14),
                tile_index: 3,
                subtile: 1,
                ramp: None
            },
            TerrainVisualCell {
                coord: c(14, 14),
                tile_index: 1,
                subtile: 0,
                ramp: Some(0)
            },
        ]
    );
    assert!(loaded.map.cell(c(1, 1)).is_none());
    let expected = StaticMap::from_cells(vec![
        (
            c(12, 14),
            TerrainCell {
                ramp: 3,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 0,
            },
        ),
        (
            c(13, 14),
            TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: true,
                edges: 0,
            },
        ),
        (
            c(14, 14),
            TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 0,
            },
        ),
    ])
    .unwrap();
    assert_eq!(loaded.map.fingerprint(), expected.fingerprint());
    assert_eq!(
        source.reads.into_inner(),
        [
            "temperatmd.ini",
            "rulesmd.ini",
            "tile02.tem",
            "second01.tem"
        ]
    );
}

#[test]
fn retail_tmp_water_is_a_surface_not_a_hard_obstacle() {
    let mut source = Source::new();
    let mut bytes = tmp(&[Some(0)]);
    let offset = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
    bytes[offset + 41] = 9;
    source.files.insert("tile02.tem".into(), bytes.into());
    let loaded = project_map("synthetic.map", MAP.as_bytes(), &source).unwrap();
    let water = loaded.map.cell(CellCoord { x: 14, y: 14 }).unwrap();
    assert_eq!(water.land_type, 3);
    assert!(!water.blocked);
    assert!(!water.allows_surface(1));
    assert!(water.allows_surface(2));
}

#[test]
fn declared_families_use_translated_tiles_and_preserve_subtile_physics() {
    let mut source = Source::new();
    let theater = THEATER.replace("ClearTile=1", "ClearTile=1\nCliffSet=1\nPaveTile=0");
    source
        .files
        .insert("temperatmd.ini".into(), Arc::from(theater.into_bytes()));
    let mut tile = tmp(&[Some(0), None, Some(3)]);
    let offset = u32::from_le_bytes(tile[24..28].try_into().unwrap()) as usize;
    tile[offset + 41] = 7; // Rock subtile of the declared cliff family.
    source.files.insert("second01.tem".into(), tile.into());
    let loaded = project_map("families.map", MAP.as_bytes(), &source).unwrap();
    let cliff = loaded.map.cell(CellCoord { x: 12, y: 14 }).unwrap();
    assert_eq!(loaded.visuals.cells[0].tile_index, 3); // raw 2 translated into set 1
    assert_eq!(cliff.land_type, 6);
    assert!(cliff.blocked);
    let paving = loaded.map.cell(CellCoord { x: 14, y: 14 }).unwrap();
    assert_eq!(paving.land_type, 8);
    assert!(!paving.blocked);

    source
        .files
        .insert("second01.tem".into(), tmp(&[Some(0), None, Some(3)]).into());
    let cap = project_map("families.map", MAP.as_bytes(), &source).unwrap();
    let cap = cap.map.cell(CellCoord { x: 12, y: 14 }).unwrap();
    assert_eq!(cap.land_type, 0);
    assert!(!cap.blocked);
}

#[test]
fn paved_roads_keep_road_material() {
    let mut source = Source::new();
    let theater = THEATER.replace("ClearTile=1", "ClearTile=1\nPavedRoads=0");
    source
        .files
        .insert("temperatmd.ini".into(), Arc::from(theater.into_bytes()));
    source.files.insert(
        "rulesmd.ini".into(),
        Arc::from(&b"[Clear]\nTrack=1\n[Road]\nTrack=1\n"[..]),
    );
    let mut bytes = tmp(&[Some(0)]);
    let offset = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
    bytes[offset + 41] = 11;
    source.files.insert("tile02.tem".into(), bytes.into());
    let loaded = project_map("road.map", MAP.as_bytes(), &source).unwrap();
    let road = loaded.map.cell(CellCoord { x: 14, y: 14 }).unwrap();
    assert_eq!(road.land_type, 1);
    assert!(!road.blocked);
}

fn map_with_two_overlays() -> String {
    format!(
        "{MAP}[Basic]\nNewINIFormat=4\n[OverlayPack]\n1=FQAAIP4MHP/+AQAA/gEA//4BAAH+8QP/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gA==\n"
    )
}

#[test]
fn railroad_overlay_sets_road_material_without_changing_cell_edges() {
    let mut source = Source::new();
    source.files.insert("rulesmd.ini".into(), Arc::from(&b"[Clear]\nTrack=1\n[Railroad]\nTrack=1\n[OverlayTypes]\n0=rail\n1=ore\n[rail]\nLand=Railroad\nNoUseTileLandType=no\n[ore]\nTiberium=yes\n"[..]));
    let original = project_map("plain.map", MAP.as_bytes(), &source).unwrap();
    let overlaid = project_map("rail.map", map_with_two_overlays().as_bytes(), &source).unwrap();
    let coord = CellCoord { x: 12, y: 14 };
    let before = original.map.cell(coord).unwrap();
    let after = overlaid.map.cell(coord).unwrap();
    assert_eq!(before.land_type, 0);
    assert_eq!(after.land_type, 1);
    assert!(!after.blocked);
    assert_eq!((after.height, after.edges), (before.height, before.edges));
}

#[test]
fn ore_overlay_keeps_underlying_road_material() {
    let mut source = Source::new();
    source.files.insert("rulesmd.ini".into(), Arc::from(&b"[Clear]\nTrack=1\n[Road]\nTrack=1\n[OverlayTypes]\n0=rail\n1=ore\n[rail]\nLand=Clear\n[ore]\nTiberium=yes\nLand=Clear\n"[..]));
    let mut bytes = tmp(&[Some(0)]);
    let offset = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
    bytes[offset + 41] = 11;
    source.files.insert("tile02.tem".into(), bytes.into());
    let original = project_map("plain.map", MAP.as_bytes(), &source).unwrap();
    let overlaid = project_map("ore.map", map_with_two_overlays().as_bytes(), &source).unwrap();
    let coord = CellCoord { x: 14, y: 14 };
    let before = original.map.cell(coord).unwrap();
    let after = overlaid.map.cell(coord).unwrap();
    assert_eq!(before.land_type, 1);
    assert_eq!(after.land_type, 1);
    assert_eq!(
        (after.blocked, after.height, after.edges),
        (before.blocked, before.height, before.edges)
    );
}

#[test]
fn only_selected_explicit_non_structural_land_overrides_the_tile() {
    for (fields, material, blocked) in [
        ("Land=Road\n", 1, false),
        ("Land=Road\nNoUseTileLandType=no\n", 0, false),
        ("Land=Road\nWall=yes\n", 0, true),
        ("", 0, false),
    ] {
        let mut source = Source::new();
        let rules = format!(
            "[Clear]\nTrack=1\n[Road]\nTrack=1\n[OverlayTypes]\n0=layer\n1=ore\n[layer]\n{fields}[ore]\nTiberium=yes\n"
        );
        source
            .files
            .insert("rulesmd.ini".into(), Arc::from(rules.into_bytes()));
        let result =
            project_map("overlay.map", map_with_two_overlays().as_bytes(), &source).unwrap();
        let tile = result.map.cell(CellCoord { x: 12, y: 14 }).unwrap();
        assert_eq!(
            (tile.land_type, tile.blocked),
            (material, blocked),
            "{fields}"
        );
    }
}

#[test]
fn missing_projection_tile_keeps_existing_error_context() {
    let mut source = Source::new();
    source.files.remove("second01.tem");
    let error = match project_map("synthetic.map", MAP.as_bytes(), &source) {
        Ok(_) => panic!("missing tile was accepted"),
        Err(error) => error,
    };
    assert_eq!(error.source, "synthetic.map");
    assert_eq!(error.section, "IsoMapPack5");
    assert_eq!(error.cell, Some(CellCoord { x: 13, y: 14 }));
}

#[test]
fn packed_retail_objects_preserve_data_and_only_opted_in_objects_unblock() {
    let mut source = Source::new();
    source.files.insert("rulesmd.ini".into(), Arc::from(&b"[Clear]\nTrack=1\n[Tiberium]\nTrack=1\n[OverlayTypes]\n0=wall\n1=tib01\n[wall]\nWall=yes\n[tib01]\nTiberium=yes\n"[..]));
    let map = format!(
        "{MAP}[Basic]\nNewINIFormat=4\n[Terrain]\n14014=TREE01\n[OverlayPack]\n1=FQAAIP4MHP/+AQAA/gEA//4BAAH+8QP/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gAUAACD+ACD/gA==\n[OverlayDataPack]\n1=FQAAIP4MHAD+AQAH/gEAAP4BAAT+8QMAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgAUAACD+ACAAgA==\n"
    )
    .replace("FQAAIP4MHAD+AQAH", "FQAAIP4MHAD+AQCl");
    let default = project_map("retail-fixture", map.as_bytes(), &source).unwrap();
    let wall = CellCoord { x: 12, y: 14 };
    let tree = CellCoord { x: 14, y: 14 };
    assert!(default.map.cell(wall).unwrap().blocked);
    assert!(default.map.cell(tree).unwrap().blocked);
    assert_eq!(
        default
            .objects
            .overlays
            .iter()
            .find(|entry| entry.cell == wall)
            .unwrap()
            .data,
        Some(0xa5)
    );
    assert_eq!(
        default
            .objects
            .overlays
            .iter()
            .find(|entry| entry.cell == wall)
            .unwrap()
            .wall_damage_stage(),
        Some(WallDamageStage(10))
    );
    assert_eq!(
        default
            .objects
            .overlays
            .iter()
            .find(|entry| entry.cell == tree)
            .unwrap()
            .data,
        Some(4)
    );
    assert_eq!(default.objects.terrain[0].name, "TREE01");
    let options = ProjectionOptions {
        dynamic_walls: vec!["wall".into()],
        dynamic_crates: vec![],
        dynamic_terrain: vec!["tree01".into()],
        retain_outside_playable: false,
        outside_structure_cells: Vec::new(),
    };
    let mapped =
        project_map_with_options("retail-fixture", map.as_bytes(), &source, &options).unwrap();
    assert!(!mapped.map.cell(wall).unwrap().blocked);
    assert!(!mapped.map.cell(tree).unwrap().blocked);
    assert!(
        mapped
            .objects
            .overlays
            .iter()
            .find(|item| item.cell == wall)
            .unwrap()
            .entity_selected
            .is_some()
    );
    assert!(mapped.objects.terrain[0].entity_selected);
    assert!(
        mapped
            .objects
            .overlays
            .iter()
            .any(|entry| entry.cell == tree && entry.tiberium)
    );
}

#[test]
fn wall_damage_stage_preserves_the_original_byte() {
    let mut record = OverlayRecord {
        cell: CellCoord { x: 1, y: 1 },
        id: 0,
        name: Some("wall".into()),
        data: Some(0xa5),
        wall: true,
        tiberium: false,
        crate_type: false,
        entity_selected: Some(OverlayEntityKind::Wall),
    };
    assert_eq!(record.wall_damage_stage(), Some(WallDamageStage(10)));
    assert_eq!(record.data, Some(0xa5));
    record.data = None;
    assert_eq!(record.wall_damage_stage(), None);
    record.data = Some(0xa5);
    record.wall = false;
    assert_eq!(record.wall_damage_stage(), None);
}

#[test]
fn selected_records_remove_only_their_own_blocking_contribution() {
    let mut source = Source::new();
    source.files.insert("rulesmd.ini".into(), Arc::from(&b"[Clear]\nTrack=1\n[OverlayTypes]\n0=wall\n1=ore\n[wall]\nWall=yes\n[ore]\nTiberium=yes\n"[..]));
    source.files.insert(
        "second01.tem".into(),
        tmp(&[Some(0), Some(0), Some(0)]).into(),
    );
    let map = format!(
        "{}[Terrain]\n14012=TREE01\n14012=ROCK01\n",
        map_with_two_overlays()
    );
    let options = ProjectionOptions {
        dynamic_walls: vec!["WALL".into()],
        dynamic_crates: vec![],
        dynamic_terrain: vec!["Tree01".into()],
        retain_outside_playable: false,
        outside_structure_cells: Vec::new(),
    };
    let projected =
        project_map_with_options("overlap.map", map.as_bytes(), &source, &options).unwrap();
    let wall = CellCoord { x: 12, y: 14 };
    let next = CellCoord { x: 13, y: 14 };
    assert!(
        projected
            .objects
            .overlays
            .iter()
            .find(|item| item.cell == wall)
            .unwrap()
            .entity_selected
            .is_some()
    );
    assert_eq!(
        projected
            .objects
            .terrain
            .iter()
            .map(|item| item.entity_selected)
            .collect::<Vec<_>>(),
        [true, false]
    );
    assert!(projected.map.cell(wall).unwrap().blocked);
    assert!(!projected.map.can_cross(wall, next));

    let without_rock = map.replace("14012=ROCK01\n", "");
    let projected =
        project_map_with_options("clear.map", without_rock.as_bytes(), &source, &options).unwrap();
    assert!(!projected.map.cell(wall).unwrap().blocked);
    assert!(projected.map.can_cross(wall, next));
    assert!(projected.map.can_cross(next, wall));

    let mut tmp = tmp(&[Some(0), Some(0), Some(0)]);
    let offset = u32::from_le_bytes(tmp[24..28].try_into().unwrap()) as usize;
    tmp[offset + 41] = 7; // Underlying rock remains blocked after selecting both records.
    source.files.insert("second01.tem".into(), tmp.into());
    let blocked =
        project_map_with_options("rock.map", without_rock.as_bytes(), &source, &options).unwrap();
    assert_eq!(blocked.map.cell(wall).unwrap().land_type, 5);
    assert!(blocked.map.cell(wall).unwrap().blocked);
    assert!(!blocked.map.can_cross(wall, next));
}

#[test]
fn structure_projection_retains_even_outside_playfield_records() {
    let source = Source::new();
    let map =
        format!("{MAP}[Basic]\nNewINIFormat=4\n[Structures]\n0=Neutral,CAOILD,128,1,1,64,None\n");
    let projected = project_map("structures.map", map.as_bytes(), &source).unwrap();
    assert_eq!(projected.objects.structures.len(), 1);
    assert_eq!(
        projected.objects.structures[0].cell,
        CellCoord { x: 1, y: 1 }
    );
    assert!(
        projected
            .map
            .cell(projected.objects.structures[0].cell)
            .is_none()
    );
}

#[test]
fn crate_projection_is_explicit_and_preserves_underlying_land() {
    let mut source = Source::new();
    source.files.insert("rulesmd.ini".into(), Arc::from(&b"[Clear]\nTrack=1\n[Water]\nTrack=0\n[OverlayTypes]\n0=box\n1=ore\n[box]\nCrate=yes\nLand=Water\n[ore]\nTiberium=yes\n"[..]));
    let map = map_with_two_overlays();
    let plain = project_map("box.map", map.as_bytes(), &source).unwrap();
    let options = ProjectionOptions {
        dynamic_crates: vec!["BOX".into()],
        ..ProjectionOptions::default()
    };
    let selected = project_map_with_options("box.map", map.as_bytes(), &source, &options).unwrap();
    let cell = CellCoord { x: 12, y: 14 };
    let record = selected
        .objects
        .overlays
        .iter()
        .find(|item| item.cell == cell)
        .unwrap();
    assert!(record.crate_type);
    assert_eq!(record.entity_selected, Some(OverlayEntityKind::Crate));
    assert_eq!(
        plain
            .objects
            .overlays
            .iter()
            .find(|item| item.cell == cell)
            .unwrap()
            .entity_selected,
        None
    );
    assert_eq!(selected.map.cell(cell).unwrap().land_type, 0);
    assert!(!selected.map.cell(cell).unwrap().blocked);
}

#[test]
fn one_native_overlay_cannot_select_both_wall_and_crate() {
    let mut source = Source::new();
    source.files.insert("rulesmd.ini".into(), Arc::from(&b"[Clear]\nTrack=1\n[OverlayTypes]\n0=hybrid\n1=ore\n[hybrid]\nWall=yes\nCrate=yes\n[ore]\nTiberium=yes\n"[..]));
    let options = ProjectionOptions {
        dynamic_walls: vec!["hybrid".into()],
        dynamic_crates: vec!["hybrid".into()],
        ..ProjectionOptions::default()
    };
    assert!(
        project_map_with_options(
            "overlap.map",
            map_with_two_overlays().as_bytes(),
            &source,
            &options
        )
        .is_err()
    );
}

#[test]
fn authored_outside_cells_are_retained_only_on_request_without_visual_expansion() {
    let source = Source::new();
    let data = MAP.replace(
        "MAAsAD0OAA4A/////wcAAA0ADgACAAAAAQAADAAOAAIAAAACAAABAAEADycAAAAAABEAAA==",
        "MAAsAD0OAA4A/////wcAAA0ADgACAAAAAQAADAAOAAIAAAACAAABAAEA/////wAAABEAAA==",
    );
    let original = project_scenario_map(
        "test",
        data.as_bytes(),
        &source,
        &ProjectionOptions::default(),
    )
    .unwrap();
    let options = ProjectionOptions {
        retain_outside_playable: true,
        ..ProjectionOptions::default()
    };
    let extended = project_scenario_map("test", data.as_bytes(), &source, &options).unwrap();
    let outside = CellCoord { x: 1, y: 1 };
    assert_eq!(original.map.is_playable(outside), None);
    assert_eq!(extended.map.is_playable(outside), Some(false));
    assert!(extended.map.cell(outside).is_some());
    assert_eq!(extended.map.is_playable(CellCoord { x: 2, y: 1 }), None);
    assert_eq!(original.visuals.cells, extended.visuals.cells);
    assert_ne!(original.map.fingerprint(), extended.map.fingerprint());
}

#[test]
fn outside_anchored_structures_block_all_existing_footprint_cells() {
    let source = Source::new();
    let data = MAP.replace(
        "MAAsAD0OAA4A/////wcAAA0ADgACAAAAAQAADAAOAAIAAAACAAABAAEADycAAAAAABEAAA==",
        "MAAsAD0OAA4A/////wcAAA0ADgACAAAAAQAADAAOAAIAAAACAAABAAEA/////wAAABEAAA==",
    );
    let outside = CellCoord { x: 1, y: 1 };
    let missing = CellCoord { x: 2, y: 1 };
    let inside = CellCoord { x: 14, y: 14 };
    let options = ProjectionOptions {
        retain_outside_playable: true,
        outside_structure_cells: vec![outside, missing, inside],
        ..ProjectionOptions::default()
    };
    let loaded = project_scenario_map("test", data.as_bytes(), &source, &options).unwrap();
    assert!(loaded.map.cell(outside).unwrap().blocked);
    assert!(loaded.map.clipped_structure_only(outside));
    assert!(loaded.map.cell(missing).is_none());
    assert!(loaded.map.cell(inside).unwrap().blocked);
    assert!(loaded.map.clipped_structure_only(inside));
    let default = project_scenario_map(
        "test",
        data.as_bytes(),
        &source,
        &ProjectionOptions {
            outside_structure_cells: vec![inside],
            ..ProjectionOptions::default()
        },
    )
    .unwrap();
    assert!(!default.map.cell(inside).unwrap().blocked);
    let base_blocked = StaticMap::from_cells_with_playability(
        loaded
            .map
            .cells()
            .map(|(coord, cell)| (coord, cell, loaded.map.is_playable(coord).unwrap()))
            .collect(),
    )
    .unwrap();
    assert_eq!(base_blocked.cell(outside), loaded.map.cell(outside));
    assert_ne!(base_blocked.fingerprint(), loaded.map.fingerprint());
}
