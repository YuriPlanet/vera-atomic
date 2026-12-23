// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn aliases_share_a_decoded_sheet_only_when_all_bytes_match() {
    let compiled = rules();
    let cfg = VisualConfig::compile(
        "v",
        "[Visual:Tank]\nKind=SHP\nImage=a.shp\nPalette=unit.pal\n[Visual:Plan]\nKind=SHP\nImage=b.shp\nPalette=unit.pal\n",
        &compiled.rules, &compiled.symbols,
    ).unwrap();
    let mut source = Source(BTreeMap::from([
        ("a.shp".into(), shp()),
        ("b.shp".into(), shp()),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    let limits = AssetLimits {
        max_decoded_pixels: 4,
        ..Default::default()
    };
    VisualAssets::load(&cfg, &source, limits).unwrap();
    *source.0.get_mut("b.shp").unwrap().last_mut().unwrap() ^= 1;
    assert!(VisualAssets::load(&cfg, &source, limits).is_err());
}

#[test]
fn distinct_headers_can_share_index_planes_without_sharing_their_offsets() {
    let compiled = compile_ini("r", "[Entity:A]\n[Entity:B]\n[Entity:C]\n").unwrap();
    let cfg=VisualConfig::compile("v",
        "[Visual:A]\nKind=SHP\nImage=a.shp\nPalette=unit.pal\n[Visual:B]\nKind=SHP\nImage=b.shp\nPalette=unit.pal\n[Visual:C]\nKind=SHP\nImage=c.shp\nPalette=unit.pal\n",
        &compiled.rules,&compiled.symbols).unwrap();
    let mut b = shp();
    b[8] = 0;
    let mut c = shp();
    c[35] = 12;
    let mut source = Source(BTreeMap::from([
        ("a.shp".into(), shp()),
        ("b.shp".into(), b),
        ("c.shp".into(), c),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    let limits = AssetLimits {
        max_decoded_pixels: 8,
        ..Default::default()
    };
    let mut assets = VisualAssets::load(&cfg, &source, limits).unwrap();
    let mut resolve = |name| {
        assets
            .resolve_frame(
                &cfg,
                &entity(compiled.symbols.template(name).unwrap().0, false),
                VisualPose::Idle { elapsed_frames: 0 },
            )
            .unwrap()
    };
    let a = resolve("A");
    let b = resolve("B");
    assert_ne!(a.frame.offset_x, b.frame.offset_x);
    assert_eq!(a.frame.rgba(), b.frame.rgba());
    source.0.get_mut("b.shp").unwrap()[35] = 11;
    assert!(VisualAssets::load(&cfg, &source, limits).is_err());
}
