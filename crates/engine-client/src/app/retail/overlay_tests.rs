// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#[cfg(feature = "window")]
#[test]
#[ignore = "requires local original game assets"]
fn retail_alamo_overlay_inventory() {
    let root = std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT");
    let map =
        super::load_retail_map(std::path::Path::new(&root), "multimd.mix", "xmp29u2.map").unwrap();
    let mut counts = std::collections::BTreeMap::new();
    for item in &map.objects.overlays {
        *counts
            .entry((
                item.id,
                item.name.clone(),
                item.tiberium,
                item.wall,
                item.crate_type,
            ))
            .or_insert(0usize) += 1;
    }
    println!("lighting={:?} overlays={counts:?}", map.lighting);
    assert_eq!(
        counts.get(&(241, Some("cafncp".into()), false, true, false)),
        Some(&58)
    );
    assert_eq!(
        counts.get(&(102, Some("tib01".into()), true, false, false)),
        Some(&202)
    );
    assert_eq!(
        counts.get(&(27, Some("gem01".into()), true, false, false)),
        Some(&54)
    );
    assert_eq!(map.lighting.unwrap().rgb, [1.0, 0.8, 0.68]);
    use engine_assets::ArchiveSource;
    let sources = super::open_visual_sources(std::path::Path::new(&root)).unwrap();
    for name in [
        "cafncp.shp",
        "cafncp.urb",
        "cafncp.tem",
        "isourb.pal",
        "uniturb.pal",
    ] {
        if let Some(bytes) = sources.read(name, 16 * 1024 * 1024).unwrap() {
            if let Ok(shp) =
                engine_assets::shp_file::ShpFile::from_bytes_bounded(&bytes, 16 * 1024 * 1024)
            {
                println!(
                    "{name}: canvas {}x{}, frames {}",
                    shp.width,
                    shp.height,
                    shp.frames.len()
                );
            } else {
                println!("{name}: {} bytes", bytes.len());
            }
        }
    }
    let data: std::collections::BTreeSet<_> = map
        .objects
        .overlays
        .iter()
        .filter(|o| o.id == 241)
        .map(|o| o.data)
        .collect();
    println!("fence data={data:?}");
    assert_eq!(
        data,
        [1, 2, 3, 4, 5, 6, 8, 9, 10].into_iter().map(Some).collect()
    );
    let rules = engine_schema::compile_ini("rules", "[Entity:Marker]\n").unwrap();
    let pack = include_str!("../../../scenarios/skirmish-pack/visuals.ini");
    let overlay = pack.split_once("[MapOverlayVisual:CAFNCP]").unwrap().1;
    let overlay = overlay
        .split_once(
            "
[",
        )
        .map_or(overlay, |(section, _)| section);
    let text = format!("[MapOverlayVisual:CAFNCP]{overlay}").replace("{ext}", "urb");
    let config =
        crate::visuals::VisualConfig::compile("visuals", &text, &rules.rules, &rules.symbols)
            .unwrap();
    let mut assets = crate::visuals::VisualAssets::load(
        &config,
        &sources,
        crate::visuals::AssetLimits::default(),
    )
    .unwrap();
    for frame in data.into_iter().flatten() {
        let sprite = assets
            .resolve_map_overlay(&config, "cafncp", frame)
            .unwrap()
            .unwrap();
        assert!(sprite.frame.width > 0 && sprite.frame.height > 0);
    }
}
