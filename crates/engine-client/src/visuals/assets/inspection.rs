// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::VisualAssets;
use crate::visuals::VisualConfig;
use engine_assets::ArchiveSource;

impl VisualAssets {
    pub(crate) fn check_projection_assets(
        &self,
        cfg: &VisualConfig,
        source: &impl ArchiveSource,
        theater: &str,
    ) {
        let mut nonempty = 0;
        let mut total = 0;
        for (id, layers) in cfg.layers.iter().enumerate() {
            for (slot, layer) in layers.iter().enumerate() {
                let Some(binding) = &self.bindings.material_by_layer[id][slot] else {
                    continue;
                };
                let name = &self.materials[binding.id as usize].image;
                let Some(shp) = self.shps.get(name) else {
                    continue;
                };
                let def = &layer.visual;
                let half = shp.frames.len() / 2;
                let start = def.idle.start as usize;
                let end = start + def.idle.frames as usize;
                if start >= end
                    || end > half
                    || !shp.frames.len().is_multiple_of(2)
                    || !cfg
                        .definition(id as u32)
                        .is_some_and(|body| body.writes_depth)
                {
                    continue;
                }
                total += 1;
                let frames = shp.frames[half + start..half + end]
                    .iter()
                    .filter(|f| f.pixels.iter().any(|p| *p != 0))
                    .count();
                if frames > 0 {
                    nonempty += 1;
                    assert!(
                        def.shadow && !def.no_shadow,
                        "{theater} {}:{} {name} has {frames} unused masks",
                        def.template_name,
                        layer.name
                    );
                }
            }
        }
        eprintln!("{theater} paired building layers: {nonempty}/{total} with nonempty shadows");
        assert!(nonempty > 0);
        for (name, model) in &self.hvas {
            if model.frame_count <= 1 {
                continue;
            }
            let animated=cfg.layers.iter().flatten().map(|layer|&layer.visual)
            .chain(cfg.defs.iter().flatten()).any(|def| {
                matches!(&def.kind,crate::visuals::VisualKind::Vxl{hva} if hva.eq_ignore_ascii_case(name))
                && def.layouts().any(|clip|clip.frames==model.frame_count)
            });
            assert!(animated, "{theater}: {name} stays on frame zero");
            if name.eq_ignore_ascii_case("shad.hva") || name.eq_ignore_ascii_case("schp.hva") {
                let changed: Vec<_> = (0..model.section_count)
                    .filter(|&i| model.get_transform(0, i) != model.get_transform(1, i))
                    .collect();
                eprintln!(
                    "{theater} {name} animated sections {changed:?}, names {:?}",
                    model.section_names
                );
                assert!(!changed.is_empty() && !changed.contains(&2));
            }
        }
        let ext = match theater {
            "TEMPERATE" => "tem",
            "SNOW" => "sno",
            "URBAN" => "urb",
            "NEWURBAN" => "ubn",
            "DESERT" => "des",
            "LUNAR" => "lun",
            _ => unreachable!(),
        };
        for i in 1..=4 {
            let name = format!("slop0{i}z.{ext}");
            let data = source.read(&name, 16 * 1024 * 1024).unwrap().unwrap();
            let shp = engine_assets::shp_file::ShpFile::from_bytes_bounded(&data, 16 * 1024 * 1024)
                .unwrap();
            assert_eq!((shp.width, shp.height), (60, 60));
            let frame = &shp.frames[0];
            assert!(frame.frame_height > 0 && frame.pixels.iter().any(|v| *v != 0));
            // Never stride an encoded source as a rectangular signed plane.
            let encoded = engine_assets::shp_file::ShpFile::encoded_frame_data(&data, 0).unwrap();
            assert!(
                encoded.len() < frame.pixels.len(),
                "{name}: revisit raw shape layout"
            );
        }
    }
}
