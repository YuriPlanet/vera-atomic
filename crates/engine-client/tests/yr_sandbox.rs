// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "app")]

use std::{path::PathBuf, process::Command};

#[test]
fn headless_loads_the_authored_map_and_scene_deterministically() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/yr-sandbox");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_vera-headless"))
            .arg("run")
            .arg("--scenario")
            .arg(&root)
            .arg("40")
            .output()
            .unwrap()
    };
    let first = run();
    let second = run();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert_eq!(first.stdout, second.stdout);
    let output = String::from_utf8(first.stdout).unwrap();
    assert!(output.contains("frames=40"), "{output}");
    assert!(output.contains("hash="), "{output}");
}
