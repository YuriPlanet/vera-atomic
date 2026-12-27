// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
#[ignore = "requires stock VXL and HVA archives"]
fn retail_rotating_turret_uses_the_animated_parts() {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let source = crate::app::retail::open_visual_sources(&root).unwrap();
    let mut samples = [0; 2];
    for (index, file) in ["disk", "disktur"].into_iter().enumerate() {
        if let Some(bytes) = source.read(&format!("{file}.vxl"), 16 << 20).unwrap() {
            assert!(
                source
                    .read(&format!("{file}.hva"), 16 << 20)
                    .unwrap()
                    .is_some()
            );
            let vxl = engine_assets::vxl_file::VxlFile::from_bytes(&bytes).unwrap();
            samples[index] = vxl.limbs.iter().map(|l| l.voxels.len()).sum::<usize>();
            eprintln!(
                "{file} limb sizes {:?}",
                vxl.limbs
                    .iter()
                    .map(|l| (&l.name, l.voxels.len(), l.bounds))
                    .collect::<Vec<_>>()
            );
        }
    }
    assert!(samples[0] > 0 && samples[1] > samples[0], "{samples:?}");
}
