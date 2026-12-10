// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn compile(
    rules: &engine_schema::Compilation,
    input: &str,
) -> Result<VisualConfig, crate::ini::IniError> {
    VisualConfig::compile_for_theater(
        "visuals.ini",
        input,
        &rules.rules,
        &rules.symbols,
        Some("TEMPERATE"),
    )
}

#[test]
fn named_smudge_art_shares_material_and_resolves_distinct_images() {
    let rules = compile_ini("rules.ini", "[Entity:Tank]\n[Entity:Other]\n").unwrap();
    let text = "[VisualAssets]\nSelectedProfile=Auto\n[AssetProfile:TEMPERATE]\nExtension=tem\n\
[Visual:Tank]\nKind=SHP\nImage=mark.tem\nPalette=isotem.pal\nSmudge.Trigger=EntityDestroyed\nSmudge.Art=Crater\n\
[Visual:Other]\nKind=SHP\nImage=mark.tem\nPalette=isotem.pal\nSmudge.Trigger=EntityDestroyed\nSmudge.Art=Crater\n\
[SmudgeVisual:Crater]\nImages=mark.{ext},deep.{ext}\nPalette=iso{ext}.pal\nAnchor=2,3\n";
    let config = compile(&rules, text).unwrap();
    let mut deep = shp_frames(&[[2, 2]]);
    for pixel in &mut deep[32..] {
        *pixel = 2;
    }
    let mut palette = vec![0; 768];
    palette[3] = 63;
    palette[7] = 63;
    let source = Source(BTreeMap::from([
        ("mark.tem".into(), shp_frames(&[[2, 2]])),
        ("deep.tem".into(), deep),
        ("isotem.pal".into(), palette),
    ]));
    let tank = rules.symbols.template("Tank").unwrap().0;
    let other = rules.symbols.template("Other").unwrap().0;
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let first = assets.resolve_smudge(&config, tank, 0).unwrap().unwrap();
    let second = assets.resolve_smudge(&config, tank, 1).unwrap().unwrap();
    let shared = assets.resolve_smudge(&config, other, 1).unwrap().unwrap();
    let saturated = assets.resolve_smudge(&config, tank, 100).unwrap().unwrap();
    assert_ne!(first.frame.rgba(), second.frame.rgba());
    assert_eq!((first.frame.offset_x, first.frame.offset_y), (-2, -3));
    assert!(Arc::ptr_eq(&shared.frame, &second.frame));
    assert!(Arc::ptr_eq(&saturated.frame, &second.frame));
    for key in [
        "Shadow=yes",
        "DepthMode=Ground",
        "DepthBias=1",
        "Frames=2",
        "Start=1",
        "Image=x",
    ] {
        assert!(compile(&rules, &format!("{text}{key}\n")).is_err(), "{key}");
    }
    assert!(
        compile(
            &rules,
            &text.replace("Smudge.Art=Crater", "Smudge.Art=Unknown")
        )
        .is_err()
    );
    assert!(
        compile(
            &rules,
            &text.replace("Images=mark.{ext},deep.{ext}", "Images=mark.{ext},")
        )
        .is_err()
    );
    let missing_stage = Source(BTreeMap::from([
        ("mark.tem".into(), shp_frames(&[[2, 2]])),
        ("isotem.pal".into(), vec![0; 768]),
    ]));
    let mut assets = VisualAssets::load(&config, &missing_stage, AssetLimits::default()).unwrap();
    assert!(assets.resolve_smudge(&config, tank, 0).unwrap().is_some());
    assert!(assets.resolve_smudge(&config, tank, 1).unwrap().is_none());
}
