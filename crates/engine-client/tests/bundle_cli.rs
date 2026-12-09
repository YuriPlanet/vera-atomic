// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "app")]

use engine_client::{app::bundle::write_map, session::SessionHost};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::{
    compile_ini,
    vrules::{StripMode, export_runtime_rules},
};
use engine_sim::HouseSetup;
use std::{
    fs,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn headless_verifies_bundle_without_original_assets_and_rejects_wrong_map() {
    let dir = std::env::temp_dir().join(format!(
        "vera-bundle-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        height: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let map = StaticMap::from_cells(vec![(CellCoord { x: 0, y: 0 }, terrain)]).unwrap();
    write_map(&dir.join("map.vamap"), &map).unwrap();
    let compilation = compile_ini("test.ini", "[Entity:Unit]\n").unwrap();
    fs::write(
        dir.join("runtime.vrules"),
        export_runtime_rules(&compilation, StripMode::Bindings).unwrap(),
    )
    .unwrap();
    let mut host = SessionHost::new(
        map,
        compilation,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![],
    )
    .unwrap();
    host.start_recording().unwrap();
    for _ in 0..3 {
        host.step(&[]).unwrap();
    }
    host.snapshot_recording()
        .unwrap()
        .write_file(dir.join("session.vareplay"))
        .unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_vera-headless"))
            .args(["verify", "--bundle"])
            .arg(&dir)
            .output()
            .unwrap()
    };
    let result = run();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stdout).contains("3 frames"));
    let different = StaticMap::from_cells(vec![(
        CellCoord { x: 0, y: 0 },
        TerrainCell {
            height: 1,
            ..terrain
        },
    )])
    .unwrap();
    write_map(&dir.join("map.vamap"), &different).unwrap();
    let result = run();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("MapMismatch"));
    fs::remove_dir_all(dir).unwrap();
}
