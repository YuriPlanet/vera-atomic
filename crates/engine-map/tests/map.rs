// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::native::parse_native_map;
use engine_map::{CellCoord, StaticMap, TerrainCell};

fn c(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn tile(height: i16, blocked: bool, edges: u8) -> TerrainCell {
    TerrainCell {
        ramp: 0,
        height,
        blocked,
        edges,
        land_type: 0,
    }
}

#[test]
fn ramp_changes_map_identity_and_overrides_preserve_other_fields() {
    let coord = CellCoord { x: -2, y: 3 };
    let original = tile(2, false, 15);
    let map = StaticMap::from_cells_with_playability(vec![(coord, original, false)]).unwrap();
    let changed = map
        .clone()
        .with_terrain_overrides(&[(coord, None, 1)])
        .unwrap();
    let mut expected = original;
    expected.ramp = 1;
    assert_eq!(changed.cell(coord), Some(expected));
    assert_eq!(changed.is_playable(coord), Some(false));
    assert_ne!(map.fingerprint(), changed.fingerprint());
    assert!(
        map.clone()
            .with_terrain_overrides(&[(coord, None, 21)])
            .is_err()
    );
    assert!(
        map.with_terrain_overrides(&[(CellCoord { x: 0, y: 0 }, None, 1)])
            .is_err()
    );
    let blocked = tile(0, true, 15);
    let marked = StaticMap::from_cells_with_playability(vec![(coord, blocked, false)])
        .unwrap()
        .with_clipped_structure_only(&[coord]);
    let changed = marked
        .with_terrain_overrides(&[(coord, Some(1), 2)])
        .unwrap();
    assert!(changed.clipped_structure_only(coord));
    assert_eq!(changed.is_playable(coord), Some(false));
}

#[test]
fn chunks_edges_and_hash_are_stable() {
    let cells = vec![
        (c(-1, 0), tile(3, false, 1)),
        (c(0, 0), tile(3, false, 4)),
        (c(8, 8), tile(1, true, 15)),
    ];
    let a = StaticMap::from_cells(cells.clone()).unwrap();
    let b = StaticMap::from_cells(cells.into_iter().rev().collect()).unwrap();
    assert_eq!(a.fingerprint(), b.fingerprint());
    assert_eq!(a.cells().count(), 3);
    assert!(a.can_cross(c(-1, 0), c(0, 0)));
    assert!(a.can_cross(c(0, 0), c(-1, 0)));
    assert!(!a.can_cross(c(0, 0), c(8, 8)));
    assert!(
        StaticMap::from_cells(vec![
            (c(0, 0), tile(0, false, 0)),
            (c(0, 0), tile(0, false, 0))
        ])
        .is_err()
    );
    let asymmetric = StaticMap::from_cells(vec![
        (c(0, 0), tile(0, false, 1)),
        (c(1, 0), tile(0, false, 0)),
    ])
    .unwrap();
    assert!(!asymmetric.can_cross(c(0, 0), c(1, 0)));
}

#[test]
fn material_controls_surface_and_map_identity_with_strict_corners() {
    let ground = tile(0, false, 15);
    let water = TerrainCell {
        land_type: 3,
        ..ground
    };
    let land = StaticMap::from_cells(vec![(c(0, 0), ground), (c(1, 0), ground)]).unwrap();
    let coast = StaticMap::from_cells(vec![(c(0, 0), ground), (c(1, 0), water)]).unwrap();
    assert_ne!(land.fingerprint(), coast.fingerprint());
    assert!(!coast.can_cross(c(0, 0), c(1, 0)));
    assert!(!coast.can_cross_surfaces(c(0, 0), c(1, 0), 2));
    assert!(coast.can_cross_surfaces(c(0, 0), c(1, 0), 3));
    let obstructed = StaticMap::from_cells(vec![
        (c(0, 0), water),
        (
            c(1, 0),
            TerrainCell {
                blocked: true,
                ..water
            },
        ),
    ])
    .unwrap();
    assert!(!obstructed.can_cross_surfaces(c(0, 0), c(1, 0), 2));
    let diagonal = StaticMap::from_cells(vec![
        (c(0, 0), ground),
        (c(1, 0), ground),
        (c(0, 1), water),
        (c(1, 1), ground),
    ])
    .unwrap();
    assert!(!diagonal.can_cross(c(0, 0), c(1, 1)));
    assert!(diagonal.can_cross_surfaces(c(0, 0), c(1, 1), 3));
    assert!(
        StaticMap::from_cells(vec![(
            c(0, 0),
            TerrainCell {
                land_type: 9,
                ..ground
            }
        )])
        .is_err()
    );
}

#[test]
fn bounded_sparse_indices_preserve_chunk_order_and_check_extremes() {
    let t = tile(0, false, 15);
    let input = vec![(c(8, -8), t), (c(-1, 8), t), (c(-1, -1), t), (c(0, 0), t)];
    let map = StaticMap::from_cells(input).unwrap();
    let bounds = map.bounds().unwrap();
    assert_eq!(
        (bounds.min(), bounds.width(), bounds.height()),
        (c(-1, -8), 10, 17)
    );
    assert_eq!(bounds.index(c(-1, -8)).unwrap().as_usize(), 0);
    assert_eq!(bounds.index(c(8, 8)).unwrap().as_usize(), 169);
    assert!(bounds.index(c(9, 8)).is_none());
    assert!(map.cell(c(0, 1)).is_none());
    assert_eq!(
        map.cells().map(|(c, _)| c).collect::<Vec<_>>(),
        vec![c(-1, -1), c(-1, 8), c(0, 0), c(8, -8)]
    );
    let max = StaticMap::from_cells(vec![
        (c(i32::MAX - 511, i32::MIN), t),
        (c(i32::MAX, i32::MIN + 511), t),
    ])
    .unwrap();
    assert_eq!(max.bounds().unwrap().len(), 512 * 512);
    assert_eq!(max.cells().count(), 2);
    assert!(StaticMap::from_cells(vec![(c(i32::MIN, 0), t), (c(i32::MAX, 0), t)]).is_err());
    assert!(StaticMap::from_cells(vec![(c(0, 0), t), (c(512, 0), t)]).is_err());
    assert!(StaticMap::from_cells(vec![(c(0, 0), t), (c(0, 512), t)]).is_err());
    assert!(StaticMap::from_cells(vec![]).unwrap().bounds().is_none());
}
#[test]
fn native_parse_validates_packs_and_dimensions() {
    let valid = "[Map]\nTheater=TEMPERATE\nSize=0,0,2,1\nLocalSize=0,0,2,1\n[IsoMapPack5]\n1=DwALABwBAAIA/////wAAABEAAA==\n";
    let map = parse_native_map("test", valid.as_bytes()).unwrap();
    assert_eq!(map.cells.len(), 1);
    assert_eq!(map.cells[0].coord, c(1, 2));
    assert_eq!(map.cells[0].tile, -1);
    assert!(
        parse_native_map(
            "test",
            valid
                .replace("DwALABwBAAIA/////wAAABEAAA==", "====")
                .as_bytes()
        )
        .is_err()
    );
    let ordered = valid.replace(
        "1=DwALABwBAAIA/////wAAABEAAA==",
        "z=DwALABwBAAIA\na=/////wAAABEAAA==",
    );
    assert_eq!(
        parse_native_map("ordered", ordered.as_bytes())
            .unwrap()
            .cells,
        map.cells
    );
    let short_overlay = format!("{valid}[OverlayPack]\n1=AwABAIH/gA==\n");
    let error = parse_native_map("short-map", short_overlay.as_bytes()).unwrap_err();
    assert_eq!(error.source, "short-map");
    assert_eq!(error.section, "OverlayPack");
    assert!(parse_native_map("test", valid.replace("2,1", "2147483647,1").as_bytes()).is_err());
    assert!(
        parse_native_map(
            "test",
            valid
                .replace("DwALABwBAAIA/////wAAABEAAA==", "AA==")
                .as_bytes()
        )
        .is_err()
    );
}

#[test]
fn projection_uses_caller_source_and_preserves_source_errors() {
    use engine_assets::{ArchiveSource, AssetError, SharedBytes};
    struct Missing;
    impl ArchiveSource for Missing {
        fn read(&self, _: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
            Ok(None)
        }
    }
    struct Failing;
    impl ArchiveSource for Failing {
        fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
            Err(AssetError::InvalidAssetName { name: name.into() })
        }
    }
    let map = b"[Map]\nTheater=TEMPERATE\nSize=0,0,2,1\nLocalSize=0,0,2,1\n[IsoMapPack5]\n1=DwALABwBAAIA/////wAAABEAAA==\n";
    let missing = engine_map::retail::project_map("test.map", map, &Missing)
        .err()
        .unwrap();
    assert_eq!(missing.source, "temperat.ini");
    assert_eq!(missing.section, "source");
    let failed = engine_map::retail::project_map("test.map", map, &Failing)
        .err()
        .unwrap();
    assert_eq!(failed.source, "temperatmd.ini");
    assert_eq!(failed.section, "source");
    let too_large = vec![0; 16 * 1024 * 1024 + 1];
    let err = engine_map::retail::project_map("large.map", &too_large, &Missing)
        .err()
        .unwrap();
    assert_eq!(err.source, "large.map");
    assert_eq!(err.section, "INI");
}
