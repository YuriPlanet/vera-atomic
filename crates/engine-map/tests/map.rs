use engine_map::native::parse_native_map;
use engine_map::{CellCoord, StaticMap, TerrainCell};

fn c(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn tile(height: i16, blocked: bool, edges: u8) -> TerrainCell {
    TerrainCell {
        height,
        blocked,
        edges,
    }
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

/// Run with VERA_RETAIL_ASSET_DIR set to a local installation.
#[test]
#[ignore = "requires local original game assets"]
fn retail_anytown_raw_records() {
    use engine_assets::{ArchiveSource, DirectorySource, mix_archive::MixArchive};
    use engine_map::native::read_retail_native_map;
    use engine_map::retail::{load_loose_map, load_retail_map};
    use std::collections::{BTreeSet, VecDeque};
    let root = std::env::var("VERA_RETAIL_ASSET_DIR").expect("set VERA_RETAIL_ASSET_DIR");
    let map = read_retail_native_map(&root, "multimd.mix", "XMP03T4.MAP").unwrap();
    assert_eq!(map.header.theater, "TEMPERATE");
    assert_eq!(map.header.size, [0, 0, 80, 85]);
    assert_eq!(map.header.local_size, [5, 5, 70, 73]);
    assert_eq!(map.cells.len(), 13_515);
    assert_eq!(
        map.cells
            .iter()
            .find(|v| v.coord == c(80, 1))
            .unwrap()
            .height,
        4
    );
    assert_eq!(map.overlay.as_ref().unwrap().len(), 512 * 512);
    assert_eq!(map.overlay_data.as_ref().unwrap().len(), 512 * 512);
    let loaded = load_retail_map(&root, "multimd.mix", "XMP03T4.MAP").unwrap();
    assert_eq!(loaded.map.cells().count(), 10286);
    let mut seen = BTreeSet::new();
    let mut largest = 0;
    for (start, cell) in loaded.map.cells() {
        if cell.blocked || !seen.insert(start) {
            continue;
        }
        let mut queue = VecDeque::from([start]);
        let mut count = 0;
        while let Some(coord) = queue.pop_front() {
            count += 1;
            for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let next = c(coord.x + dx, coord.y + dy);
                if loaded.map.can_cross(coord, next) && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        largest = largest.max(count);
    }
    assert!(largest >= 1000, "largest component {largest}");
    let dir = DirectorySource::open(&root).unwrap();
    let mix = MixArchive::from_shared(
        dir.read("multimd.mix", 1024 * 1024 * 1024)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    let bytes = mix.read("XMP03T4.MAP", 16 * 1024 * 1024).unwrap().unwrap();
    let temp = std::env::temp_dir().join(format!("vera-map-smoke-{}.map", std::process::id()));
    std::fs::write(&temp, &*bytes).unwrap();
    let loose = load_loose_map(&root, &temp);
    std::fs::remove_file(&temp).unwrap();
    assert_eq!(loaded.map.fingerprint(), loose.unwrap().map.fingerprint());
    println!(
        "largest={largest} fingerprint={:016x}",
        loaded.map.fingerprint()
    );
}
