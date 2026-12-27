// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    compile_ini,
    vrules::{StripMode, export_runtime_rules, read_runtime_rules},
};

#[test]
fn scatter_settings_have_ini_defaults_and_round_trip() {
    for (text, expected) in [
        ("", (2, true, true)),
        (
            "[Pathfinding]\nScatterChainDepth=0\nScatterAllSubCells=no\nPreScatterOnContact=no\n",
            (0, false, false),
        ),
        ("[Pathfinding]\nScatterChainDepth=255\n", (255, true, true)),
    ] {
        let compiled = compile_ini("scatter.ini", text).unwrap();
        let policy = &compiled.rules.pathfinding;
        assert_eq!(
            (
                policy.scatter_chain_depth,
                policy.scatter_all_subcells,
                policy.pre_scatter_on_contact
            ),
            expected
        );
        let bytes = export_runtime_rules(&compiled, StripMode::All).unwrap();
        let decoded = read_runtime_rules(&bytes).unwrap();
        assert_eq!(decoded.rules.pathfinding, *policy);
        assert_eq!(decoded.rules.to_bytes(), compiled.rules.to_bytes());
    }
    for text in [
        "ScatterChainDepth=-1",
        "ScatterChainDepth=256",
        "ScatterAllSubCells=maybe",
        "PreScatterOnContact=2",
    ] {
        assert!(
            compile_ini("invalid.ini", &format!("[Pathfinding]\n{text}\n")).is_err(),
            "{text}"
        );
    }
}
