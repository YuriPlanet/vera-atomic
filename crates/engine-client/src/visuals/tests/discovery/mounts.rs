// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! The default pack declares required physical parts. Mod-only filename
//! discovery must not hide a broken mount or introduce a legacy second gun.
use super::VisualConfig;

pub(super) fn check(config: &VisualConfig, symbols: &engine_schema::Symbols, theater: &str) {
    let parts: &[(&str, &[&str])] = &[
        ("MTNK", &["gtnktur", "gtnkbarl"]),
        ("HTNK", &["htnktur", "htnkbarl"]),
        ("APOC", &["mtnktur", "mtnkbarl"]),
        ("SREF", &["sreftur", "sreftur1", "sreftur2", "sreftur3"]),
        ("DISK", &["disktur"]),
        ("ROBO", &["robotur"]),
        ("TTNK", &["ttnktur"]),
        ("TELE", &["teletur"]),
        ("YTNK", &["ytnktur"]),
        ("CAOS", &[]),
    ];
    for &(name, images) in parts {
        let id = symbols.template(name).unwrap().0;
        let layers: Vec<_> = config
            .layers(id)
            .iter()
            .filter(|l| l.turret_facing)
            .collect();
        assert_eq!(layers.len(), images.len(), "{theater} {name}");
        for part in images {
            let image = format!("{part}.vxl");
            let hva = format!("{part}.hva");
            let layer = layers
                .iter()
                .find(|l| l.visual.image == image)
                .unwrap_or_else(|| panic!("{theater} {name} lacks {image}"));
            assert!(
                matches!(&layer.visual.kind, crate::visuals::VisualKind::Vxl {hva: file} if file == &hva)
            );
            assert!(
                layer.pickable && layer.visual.shadow && !layer.visual.optional,
                "{theater} {image}"
            );
        }
    }
}
