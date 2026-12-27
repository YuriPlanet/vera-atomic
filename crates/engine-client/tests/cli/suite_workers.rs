// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "app")]

use std::{
    fs,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn golden_suite_record_and_verify_are_identical_across_workers() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "vera-suite-workers-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir(&root).unwrap();
    let binary = env!("CARGO_BIN_EXE_vera-headless");
    for (suite, hashes) in [
        (
            "movement-lifecycle",
            include_str!("../fixtures/movement-lifecycle-hashes.txt"),
        ),
        ("combat", include_str!("../fixtures/combat-hashes.txt")),
    ] {
        let final_hash = hashes.lines().next_back().unwrap();
        let modes = [None, Some("1"), Some("4"), Some("8")];
        let path = root.join(format!("{suite}.vareplay"));
        let mut baseline = None;
        for workers in modes {
            let mut record = Command::new(binary);
            record.args(["record", "--suite", suite]).arg(&path);
            if let Some(workers) = workers {
                record.args(["--workers", workers]);
            }
            let result = record.output().unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            assert!(String::from_utf8_lossy(&result.stdout).starts_with("recorded_frames=500 "));
            let bytes = fs::read(&path).unwrap();
            if let Some(expected) = &baseline {
                assert_eq!(&bytes, expected, "{suite} workers={workers:?}");
            } else {
                baseline = Some(bytes);
            }
            fs::remove_file(&path).unwrap();
        }
        // Every recording is byte-identical. Exercise each verifier once on those exact bytes.
        fs::write(&path, baseline.unwrap()).unwrap();
        for workers in modes {
            let mut verify = Command::new(binary);
            verify.args(["verify", "--suite", suite]).arg(&path);
            if let Some(workers) = workers {
                verify.args(["--workers", workers]);
            }
            let result = verify.output().unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            assert_eq!(
                String::from_utf8_lossy(&result.stdout).trim(),
                format!("verified_frames=500 final_hash={final_hash}")
            );
        }
        fs::remove_file(path).unwrap();
    }
    for options in [
        &["--workers"][..],
        &["--workers", "2"],
        &["--workers", "0"],
        &["--workers", "9"],
        &["--workers", "04"],
        &["--workers", "1", "--workers", "4"],
        &["--bogus", "1"],
    ] {
        let path = root.join("invalid.vareplay");
        let result = Command::new(binary)
            .args(["record", "--suite", "combat"])
            .arg(&path)
            .args(options)
            .output()
            .unwrap();
        assert!(!result.status.success(), "accepted {options:?}");
        assert!(!path.exists());
    }
    let trace_path = root.join("trace.txt");
    let trace = Command::new(binary)
        .args(["record", "--suite", "combat", "--trace"])
        .arg(&trace_path)
        .args(["--workers", "1"])
        .output()
        .unwrap();
    assert!(!trace.status.success());
    assert!(!trace_path.exists());
    fs::remove_dir(root).unwrap();
}
