// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_assets::{ArchiveSource, hva_file::HvaFile, shp_file::ShpFile, vxl_file::VxlFile};

#[test]
#[ignore = "reads the installed retail archives from VERA_ASSET_ROOT"]
fn retail_skirmish_shadow_sources_resolve_without_copying_assets() {
    let root = std::env::var_os("VERA_ASSET_ROOT").unwrap();
    let source = crate::app::retail::open_visual_sources(std::path::Path::new(&root)).unwrap();
    for name in ["htnk", "beag"] {
        let vxl = source
            .read(&format!("{name}.vxl"), 16 * 1024 * 1024)
            .unwrap()
            .unwrap();
        let hva = source
            .read(&format!("{name}.hva"), 16 * 1024 * 1024)
            .unwrap()
            .unwrap();
        let vxl = VxlFile::from_bytes_bounded(&vxl, crate::visuals::voxel::DECODE_LIMITS).unwrap();
        let hva = HvaFile::from_bytes(&hva).unwrap();
        let shadow = crate::visuals::voxel::rasterize_shadow(
            &vxl,
            &hva,
            0,
            0,
            Default::default(),
            if name == "beag" { 0.7 } else { 1. },
        )
        .unwrap();
        assert!(
            shadow
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] != 0)
        );
    }
    let bytes = source
        .read("infshdw.shp", 16 * 1024 * 1024)
        .unwrap()
        .unwrap();
    let shp = ShpFile::from_bytes_bounded(&bytes, 16 * 1024 * 1024).unwrap();
    assert!(
        shp.frames
            .get(1)
            .is_some_and(|frame| frame.pixels.iter().any(|&p| p != 0))
    );
}
