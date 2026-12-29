// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::VisualAssets;
use crate::visuals::VisualConfig;
use engine_assets::ArchiveSource;

impl VisualAssets {
    #[cfg(feature = "window")]
    pub(crate) fn primary_shp_frame_count(&self, template: u32) -> Option<usize> {
        let binding = self
            .bindings
            .material_by_template
            .get(template as usize)?
            .as_ref()?;
        let image = &self.materials[binding.id as usize].image;
        Some(self.shps.get(image)?.frames.len())
    }

    fn check_building_anchors(&self, cfg: &VisualConfig, theater: &str) {
        let check = |def: &super::VisualDef, id: u32| {
            let image = &self.materials[id as usize].image;
            let shp = &self.shps[image];
            let center = [i32::from(shp.width) / 2, i32::from(shp.height) / 2];
            let [x, y] = def.shp_anchor(shp);
            assert_eq!(
                [x, y - crate::HALF_HEIGHT as i32],
                center,
                "{theater} {} {image}",
                def.template_name
            );
        };
        let mut bodies = 0;
        let mut layers = 0;
        for (id, def) in cfg.defs.iter().enumerate() {
            let Some(def) = def else { continue };
            if def.depth_mode.alignment().is_none() && def.connectivity.is_none() {
                continue;
            }
            let binding = self.bindings.material_by_template[id].as_ref().unwrap();
            check(def, binding.id);
            bodies += 1;
            for (slot, layer) in cfg.layers[id].iter().enumerate() {
                if !matches!(
                    layer.name.as_str(),
                    "Layer_BuildUp"
                        | "Layer_DamagedBody"
                        | "Layer_Occupied"
                        | "Layer_OccupiedDamage"
                        | "Layer_Flag"
                        | "Layer_Open"
                        | "Layer_OpenDamaged"
                        | "Layer_Ready"
                        | "Layer_ReadyDamaged"
                        | "Layer_Close"
                        | "Layer_CloseDamaged"
                ) {
                    continue;
                }
                let binding = self.bindings.material_by_layer[id][slot].as_ref().unwrap();
                check(&layer.visual, binding.id);
                layers += 1;
            }
        }
        eprintln!("{theater} aligned building canvases: {bodies} bodies, {layers} layers");
        assert!(bodies >= 219 && layers >= 400);
    }

    pub(crate) fn check_projection_assets(
        &self,
        cfg: &VisualConfig,
        source: &impl ArchiveSource,
        theater: &str,
    ) {
        self.check_building_anchors(cfg, theater);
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

#[test]
#[ignore = "requires installed skirmish assets and optional expansion palettes"]
fn retail_extension_palette_resolves_seventeen_real_sheets_with_native_fallback() {
    use engine_schema::{RuleSources, compile_layers};
    use std::path::Path;

    let root = std::env::var_os("VERA_ASSET_ROOT").unwrap();
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let mut source = crate::app::retail::open_visual_sources(Path::new(&root)).unwrap();
    source.mount_pack(&pack).unwrap();
    let rules = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let compiled = compile_layers(&rules.layers().collect::<Vec<_>>()).unwrap();
    let mut text = VisualConfig::read(pack.join("visuals.ini")).unwrap();
    text.push('\n');
    text.push_str(
        &VisualConfig::read(pack.join("testing/expansion-animations.visuals.ini")).unwrap(),
    );
    let config = VisualConfig::compile_for_theater(
        "v",
        &text,
        &compiled.rules,
        &compiled.symbols,
        Some("TEMPERATE"),
    )
    .unwrap();
    let mut assets =
        VisualAssets::load(&config, &source, crate::visuals::AssetLimits::default()).unwrap();
    let loaded = source.read_with_origin("animts.pal", 768).unwrap();
    let expected = if loaded.is_some() {
        "animts.pal"
    } else {
        "anim.pal"
    };
    let mut images = std::collections::BTreeSet::new();
    for (i, c) in config.animations.clips.iter().enumerate() {
        if c.visual.palette != "animts.pal" {
            continue;
        }
        let material = &assets.materials[assets.bindings.material_by_animation[i]
            .as_ref()
            .unwrap()
            .id as usize];
        assert_eq!(material.palette, expected);
        let image = material.image.clone();
        let count = assets.shps[&image].frames.len();
        assert_eq!(count, c.visual.idle.frames as usize, "{image}");
        let mut live = 0;
        for stage in 0..count {
            let art = assets.animation_frame(&config, i, stage as u64).unwrap();
            if art
                .frame
                .rgba()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] > 0)
            {
                live += 1;
            }
        }
        assert!(live > 0, "{image}");
        images.insert(image);
    }
    assert_eq!(images.len(), 17);
    assert_eq!(images.iter().filter(|n| n.starts_with("sqdg_")).count(), 8);
    for clip in ["Anim_ShellImpact", "Anim_tstimpct", "Anim_IFVImpact"] {
        let def = config
            .animations
            .clips
            .iter()
            .find(|v| v.name == clip)
            .unwrap();
        assert_eq!(def.visual.depth_bias, 0);
    }
    println!(
        "F16 {expected}: {} sheets, eight weapon directions and nine asset fixtures",
        images.len()
    );
}
