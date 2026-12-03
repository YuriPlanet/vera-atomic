// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_assets::{AssetError, SharedBytes};
use std::{cell::RefCell, sync::Arc};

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
                height: 0,
                blocked: false,
                edges: 0,
            },
        ),
        (
            c(13, 14),
            TerrainCell {
                height: 0,
                blocked: true,
                edges: 0,
            },
        ),
        (
            c(14, 14),
            TerrainCell {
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
    );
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
        Some(7)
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
        dynamic_terrain: vec!["tree01".into()],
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
            .any(|entry| entry.cell == tree && entry.tiberium)
    );
}
