// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "app")]

use std::{
    fs,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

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
            .args(["run", "--scenario", "yr-sandbox", "0", flag])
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
        .args(["record", "--scenario", "yr-sandbox"])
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
        .args(["verify", "--scenario", "yr-sandbox"])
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
