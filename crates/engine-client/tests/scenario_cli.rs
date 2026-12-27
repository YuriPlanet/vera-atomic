// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "app")]

use std::{
    fs,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn headless_compiles_visual_lighting_and_ignores_map_lighting_text() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::env::temp_dir().join(format!("vera-visual-light-{}-{unique}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let map = root.join("test.map");
    let visuals = root.join("visuals.ini");
    let original = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("scenarios/skirmish-pack/scenario.map"),
    )
    .unwrap();
    assert!(original.contains("Ambient=1.000000"));
    fs::write(&visuals, "[Lighting]\nAmbient=.4\nRed=.8\n").unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_vera-headless"))
            .args(["run", "--scenario", "skirmish-pack", "--map"])
            .arg(&map)
            .arg("--visuals")
            .arg(&visuals)
            .arg("0")
            .output()
            .unwrap()
    };
    fs::write(&map, original.replace("Ambient=1.000000", "Ambient=.2")).unwrap();
    let first = run();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    fs::write(
        &map,
        original.replace("Ambient=1.000000", "Ambient=invalid"),
    )
    .unwrap();
    let second = run();
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert_eq!(first.stdout, second.stdout);
    fs::write(&visuals, "[Lighting]\nAmbient=NaN\n").unwrap();
    let invalid = run();
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("visuals.ini:2"));
    fs::remove_file(map).unwrap();
    fs::remove_file(visuals).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
fn spawn_inspection_uses_new_verb_and_old_alias_is_rejected() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cncnet-l1");
    let output = Command::new(env!("CARGO_BIN_EXE_vera-headless"))
        .args(["spawn", "inspect"])
        .arg(&fixture)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("houses=2"));
    let retired = Command::new(env!("CARGO_BIN_EXE_vera-headless"))
        .arg("inspect-spawn")
        .arg(fixture)
        .output()
        .unwrap();
    assert!(!retired.status.success());
}

#[test]
fn headless_rejects_invalid_presentation_overrides_without_assets() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "vera-invalid-presentation-{}-{unique}.ini",
        std::process::id()
    ));
    fs::write(&path, "[Invalid]\nBad=Value\n").unwrap();
    for flag in ["--sidebar", "--strings", "--ui-layout"] {
        let output = Command::new(env!("CARGO_BIN_EXE_vera-headless"))
            .args(["run", "--scenario", "skirmish-pack", "0", flag])
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            !output.status.success(),
            "{flag}: {}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(&path.display().to_string()),
            "{flag}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let replay = path.with_extension("vareplay");
    let recorded = Command::new(env!("CARGO_BIN_EXE_vera-headless"))
        .args(["record", "--scenario", "skirmish-pack"])
        .arg(&replay)
        .arg("1")
        .output()
        .unwrap();
    assert!(
        recorded.status.success(),
        "{}",
        String::from_utf8_lossy(&recorded.stderr)
    );
    let verified = Command::new(env!("CARGO_BIN_EXE_vera-headless"))
        .args(["verify", "--scenario", "skirmish-pack"])
        .arg(&replay)
        .args(["--sidebar"])
        .arg(&path)
        .args(["--visuals"])
        .arg(&path)
        .args(["--audio"])
        .arg(&path)
        .args(["--ai"])
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        verified.status.success(),
        "{}",
        String::from_utf8_lossy(&verified.stderr)
    );
    fs::remove_file(replay).unwrap();
    fs::remove_file(path).unwrap();
}

#[cfg(feature = "window")]
#[test]
fn window_rejects_assets_flag_on_spawn_or_legacy_paths() {
    for args in [
        vec!["-SPAWN", "--assets", "."],
        vec![".", "a.mix", "a.map", "--assets", "."],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_vera-client"))
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("--assets is supported only"));
    }
}
