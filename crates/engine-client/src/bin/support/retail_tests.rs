// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

/// Run with VERA_RETAIL_ASSET_DIR set to a local installation.
#[test]
#[ignore = "requires local original game assets"]
fn retail_anytown_raw_records() {
    use super::{load_loose_map, load_retail_map};
    use engine_assets::{ArchiveSource, DirectorySource, mix_archive::MixArchive};
    use engine_map::{CellCoord, native::read_native_map};
    fn c(x: i32, y: i32) -> CellCoord {
        CellCoord { x, y }
    }
    use std::collections::{BTreeSet, VecDeque};
    let root = std::env::var("VERA_RETAIL_ASSET_DIR").expect("set VERA_RETAIL_ASSET_DIR");
    let root = std::path::Path::new(&root);
    let dir = DirectorySource::open(root).unwrap();
    let mix = MixArchive::from_shared(
        dir.read("multimd.mix", 1024 * 1024 * 1024)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    let map = read_native_map(&mix, "XMP03T4.MAP").unwrap();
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
    let loaded = load_retail_map(root, "multimd.mix", "XMP03T4.MAP").unwrap();
    assert_eq!(loaded.map.cells().count(), 10286);
    assert_eq!(loaded.map.fingerprint(), 0x9ac8cea222741b15);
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
    let dir = DirectorySource::open(root).unwrap();
    let mix = MixArchive::from_shared(
        dir.read("multimd.mix", 1024 * 1024 * 1024)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    let bytes = mix.read("XMP03T4.MAP", 16 * 1024 * 1024).unwrap().unwrap();
    let temp = std::env::temp_dir().join(format!("vera-map-smoke-{}.map", std::process::id()));
    std::fs::write(&temp, &*bytes).unwrap();
    let loose = load_loose_map(root, &temp);
    std::fs::remove_file(&temp).unwrap();
    assert_eq!(loaded.map.fingerprint(), loose.unwrap().map.fingerprint());
    println!(
        "largest={largest} fingerprint={:016x}",
        loaded.map.fingerprint()
    );
}

fn mix(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut result = Vec::new();
    result.extend_from_slice(&0u16.to_le_bytes());
    result.extend_from_slice(&0u16.to_le_bytes());
    result.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    let body_len: usize = entries.iter().map(|(_, data)| data.len()).sum();
    result.extend_from_slice(&(body_len as u32).to_le_bytes());
    let mut offset = 0u32;
    for (name, data) in entries {
        result.extend_from_slice(&engine_assets::mix_hash::mix_hash(name).to_le_bytes());
        result.extend_from_slice(&offset.to_le_bytes());
        result.extend_from_slice(&(data.len() as u32).to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in entries {
        result.extend_from_slice(data);
    }
    result
}

struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new() -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "vera-retail-stack-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn put(&self, name: &str, data: &[u8]) {
        std::fs::write(self.0.join(name), data).unwrap();
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn retail_stack_preserves_loose_patch_child_and_outer_precedence() {
    use engine_assets::ArchiveSource;
    let dir = TempDir::new();
    let child1 = mix(&[("child.dat", b"md"), ("nested.dat", b"first")]);
    let child2 = mix(&[("child.dat", b"base"), ("nested.dat", b"second")]);
    let outer1 = mix(&[
        ("localmd.mix", &child1),
        ("outer.dat", b"md"),
        ("patch.dat", b"outer"),
    ]);
    let outer2 = mix(&[("localmd.mix", &child2), ("outer.dat", b"base")]);
    let patch = mix(&[
        ("patch.dat", b"patch"),
        ("child.dat", b"patch"),
        ("loose.dat", b"patch"),
    ]);
    dir.put("ra2md.mix", &outer1);
    dir.put("ra2.mix", &outer2);
    dir.put("expandmd01.mix", &patch);
    dir.put("loose.dat", b"loose");
    let sources = super::source_stack(&dir.0).unwrap();
    for (name, expected) in [
        ("loose.dat", &b"loose"[..]),
        ("patch.dat", &b"patch"[..]),
        ("child.dat", &b"patch"[..]),
        ("nested.dat", &b"first"[..]),
        ("outer.dat", &b"md"[..]),
    ] {
        assert_eq!(
            &*sources.read(name, 100).unwrap().unwrap(),
            expected,
            "{name}"
        );
    }
    assert!(sources.read("missing.dat", 100).unwrap().is_none());
    drop(sources);
    let loose_child = mix(&[("nested.dat", b"loose-child")]);
    dir.put("localmd.mix", &loose_child);
    let sources = super::source_stack(&dir.0).unwrap();
    assert_eq!(
        &*sources.read("nested.dat", 100).unwrap().unwrap(),
        b"loose-child"
    );
    assert!(sources.read("nested.dat", 1).is_err());
}

#[test]
fn retail_stack_reports_missing_and_invalid_packages() {
    let dir = TempDir::new();
    let error = super::source_stack(&dir.0).err().unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str()),
        ("ra2md.mix", "source")
    );
    dir.put("ra2md.mix", b"bad");
    let error = super::source_stack(&dir.0).err().unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str()),
        ("ra2md.mix", "MIX")
    );
    let bad_child = mix(&[("localmd.mix", b"bad")]);
    dir.put("ra2md.mix", &bad_child);
    dir.put("ra2.mix", &mix(&[]));
    let error = super::source_stack(&dir.0).err().unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str()),
        ("localmd.mix", "MIX")
    );
    dir.put("localmd.mix", &mix(&[]));
    dir.put("expandmd01.mix", b"bad");
    let error = super::source_stack(&dir.0).err().unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str()),
        ("expandmd01.mix", "MIX")
    );
}

#[test]
fn retail_map_loader_reports_missing_or_invalid_map_package_and_entry() {
    let dir = TempDir::new();
    let empty = mix(&[]);
    dir.put("ra2md.mix", &empty);
    dir.put("ra2.mix", &empty);
    let error = super::load_retail_map(&dir.0, "maps.mix", "test.map")
        .err()
        .unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str()),
        ("maps.mix", "source")
    );
    dir.put("maps.mix", b"bad");
    let error = super::load_retail_map(&dir.0, "maps.mix", "test.map")
        .err()
        .unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str()),
        ("maps.mix", "MIX")
    );
    dir.put("maps.mix", &empty);
    let error = super::load_retail_map(&dir.0, "maps.mix", "test.map")
        .err()
        .unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str()),
        ("test.map", "source")
    );
}
