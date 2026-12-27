// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_assets::{ArchiveSource, pal_file::Palette, shp_file::ShpFile};
use std::path::Path;

#[test]
#[ignore = "requires local YR archives"]
fn retail_roster_cameos_decode() {
    let root = std::env::var_os("VERA_ASSET_ROOT").expect("VERA_ASSET_ROOT");
    let source = crate::app::retail::open_cameo_sources(Path::new(&root)).unwrap();
    let pal = Palette::from_bytes(&source.read("cameo.pal", 768).unwrap().unwrap()).unwrap();
    let roster = include_str!("../../../../../docs/reference/unit-registry.csv");
    let mut errors = Vec::new();
    let mut counts = [0; 2];
    for line in roster.lines().skip(1) {
        // Last two columns are scalar asset identifiers and footprints.
        let name = line.rsplit(',').nth(1).unwrap();
        let file = format!("{name}.shp");
        let valid = source
            .read(&file, 4 * 1024 * 1024)
            .unwrap()
            .and_then(|bytes| ShpFile::from_bytes_bounded(&bytes, 256 * 256).ok())
            .and_then(|shp| shp.frame_to_rgba(0, &pal).ok())
            .is_some_and(|rgba| rgba.as_chunks::<4>().0.iter().any(|px| px[3] != 0));
        if !valid {
            errors.push(file);
        }
        let level: i32 = line.split(',').nth(3).unwrap().parse().unwrap();
        counts[usize::from(!(1..=10).contains(&level))] += 1;
    }
    assert_eq!(counts, [125, 1], "stock tech tree and pack extensions");
    assert!(errors.is_empty(), "{errors:?}");
}
