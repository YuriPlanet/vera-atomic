// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::{fs, path::PathBuf};

struct Bundle(PathBuf);
impl Drop for Bundle {
    fn drop(&mut self) {
        for name in ["visuals.ini", "library.ini", "actions.ini"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

fn bundle(name: &str, library: &str, actions: &str) -> ConfigFiles {
    let dir = std::env::temp_dir().join(format!("vera-preflight-{name}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let root = Bundle(dir);
    let path = root.0.join("visuals.ini");
    fs::write(
        &path,
        "[#include]\nLibrary=library.ini\nActions=actions.ini\n",
    )
    .unwrap();
    fs::write(root.0.join("library.ini"), library).unwrap();
    fs::write(root.0.join("actions.ini"), actions).unwrap();
    ConfigPaths {
        visuals: Some(path),
        ..Default::default()
    }
    .read()
    .unwrap()
}

#[test]
fn preflight_reports_included_animation_and_affected_bindings() {
    let files = bundle(
        "included",
        "\u{feff}; art\r\n[Animation:Frozen]\r\nImage=frozen.shp\r\nPalette=anim.pal\r\nFrames=2",
        "[AnimationBinding:Freeze]\nTrigger=EntityDestroyed\nSubject=LateUnit\nAnimList=Frozen",
    );
    let error = files.locate_asset_error(
        ini::diagnostic("frozen.shp", "visual asset", 0, "asset not found"),
        Some("SNOW"),
    );
    assert_eq!(error.source, "library.ini");
    assert_eq!(error.line, 3);
    assert_eq!(error.section, "Animation:Frozen");
    for item in ["Image=frozen.shp", "AnimationBinding:Freeze", "LateUnit"] {
        assert!(error.message.contains(item), "{error}");
    }
}

#[test]
fn preflight_decodes_late_clips_and_names_the_active_preset_in_both_files() {
    let rules = engine_schema::compile_ini("rules.ini", "[Entity:Later]\n").unwrap();
    let actions = "[Animation:Hit]\n@Preset=Effect\n[AnimationBinding:Last]\nTrigger=EntityDestroyed\nSubject=Later\nAnimList=Hit";
    let load = |image: &str, palette: &str, frames: u16| {
        let lib = format!(
            "[VisualPreset:Effect]\nHost=Animation\nImage={image}\nPalette={palette}\nFrames={frames}\n"
        );
        let f = bundle("clip", &lib, actions);
        let c = f
            .visual_config_for_theater(&rules.rules, &rules.symbols, Some("SNOW"), None)?
            .unwrap();
        f.load_visuals(c, &super::discovery_tests::Source, None, Some("SNOW"))
    };
    let missing = load("missing.shp", "unit.pal", 1)
        .err()
        .unwrap()
        .to_string();
    for text in [
        "actions.ini:2 [Animation:Hit]",
        "library.ini:3 [VisualPreset:Effect]",
        "Image=missing.shp",
        "theater SNOW",
        "Subject=Later",
    ] {
        assert!(missing.contains(text), "{missing}");
    }
    let bad_palette = load("gaank.sno", "missing.pal", 1)
        .err()
        .unwrap()
        .to_string();
    assert!(
        bad_palette.contains("library.ini:4 [VisualPreset:Effect] Palette"),
        "{bad_palette}"
    );
    let broken = load("unit.pal", "unit.pal", 1).err().unwrap().to_string();
    assert!(broken.contains("Image=unit.pal"), "{broken}");
    let excess = load("gaank.sno", "unit.pal", 2).err().unwrap().to_string();
    assert!(excess.contains("exceeds SHP frame count"), "{excess}");
    assert!(load("gaank.sno", "unit.pal", 1).is_ok());
}

#[test]
fn preflight_requires_reachable_bodies_but_not_unrelated_theater_props_or_hidden_logic() {
    let rules =
        engine_schema::compile_ini("rules.ini", "[Entity:Tree]\n[Entity:Marker]\n").unwrap();
    let actions = "[EffectFallbacks]\nBodyMarkers=no\n[OptionalVisual:Irrelevant]\nImage=never.shp\n[HiddenBody:Marker]";
    let art = "[Visual:Tree]\nKind=SHP\nImage=tree.sno\nPalette=unit.pal\nOptional=yes\n";
    let compile = |art: &str| {
        bundle("tree", art, actions)
            .visual_config_for_theater(&rules.rules, &rules.symbols, Some("SNOW"), None)
            .map(Option::unwrap)
    };
    assert!(compile("").unwrap_err().message.contains("Tree"));
    let bad = compile(&art.replace("Optional=yes", "Optional=perhaps")).unwrap_err();
    assert_eq!(bad.source, "library.ini");
    let mut cfg = compile(art).unwrap();
    let f = bundle("tree", art, actions);
    let load = |cfg| f.load_visuals(cfg, &super::discovery_tests::Source, None, Some("SNOW"));
    assert!(load(cfg.clone()).is_ok());
    cfg.require_map_bodies(
        &rules.symbols,
        [("Tree", engine_map::CellCoord { x: 1, y: 2 })].into_iter(),
    );
    let issue = load(cfg).err().unwrap();
    assert_eq!((issue.source.as_str(), issue.line), ("library.ini", 3));
}
