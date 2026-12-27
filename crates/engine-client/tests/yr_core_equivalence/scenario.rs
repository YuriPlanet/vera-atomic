// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Exports, pack};
use std::process::Command;

#[test]
fn three_independent_scenario_routes_record_identical_replays() {
    let root = pack();
    let out = Exports::new();
    let library = out.export(
        "preset",
        &root.join("yr-core/library.ini"),
        "yr-core.vrules",
        None,
    );
    let runtime = out.export("skirmish", &root, "skirmish.vrules", None);
    let mut recordings = vec![];
    for (name, rules, preset) in [
        ("plain", None, None),
        ("library", Some(root.join("rules/rules.ini")), Some(library)),
        ("runtime", Some(runtime), None),
    ] {
        let replay = out.0.join(format!("{name}.vareplay"));
        let run = |action: &str| {
            let mut command = Command::new(env!("CARGO_BIN_EXE_vera-headless"));
            command
                .current_dir(&out.0)
                .args([action, "--scenario", "skirmish-pack"]);
            if let Some(r) = rules.as_ref() {
                command.arg("--rules").arg(r);
            }
            if let Some(p) = preset.as_ref() {
                command.arg("--presets").arg(p);
            }
            command.arg(&replay);
            if action == "record" {
                command.arg("40");
            }
            let result = command.output().unwrap();
            assert!(
                result.status.success(),
                "{name} {action}: {}",
                String::from_utf8_lossy(&result.stderr)
            );
            String::from_utf8(result.stdout).unwrap()
        };
        let record = run("record");
        assert!(
            record.contains("frames=40 live=11 hash="),
            "{name}: {record}"
        );
        let verify = run("verify");
        assert!(verify.contains("verified_frames=40"), "{name}: {verify}");
        assert_eq!(record.rsplit('=').next(), verify.rsplit('=').next());
        let bytes = std::fs::read(replay).unwrap();
        if let Some((prev, reference)) = recordings.first() {
            assert!(&bytes == reference, "{prev} and {name} differ");
        }
        recordings.push((name, bytes));
    }
}
