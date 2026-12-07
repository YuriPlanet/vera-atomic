// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{SurfaceMask, compile_ini};

#[test]
fn footprint_surface_policy_is_typed_and_rejects_non_ground_planes() {
    let rules = compile_ini(
        "footprint.ini",
        "[Entity:Default]\n[Entity:Mixed]\nFootprint.Surfaces=Ground|Water\n",
    )
    .unwrap();
    let default = rules.symbols.template("Default").unwrap();
    let mixed = rules.symbols.template("Mixed").unwrap();
    assert_eq!(
        rules.rules.templates()[default.0 as usize].footprint_surfaces,
        None
    );
    assert_eq!(
        rules.rules.templates()[mixed.0 as usize].footprint_surfaces,
        Some(SurfaceMask(3))
    );
    for input in ["Air", "Ground|Air", "Water|Water", "Bogus"] {
        assert!(
            compile_ini(
                "invalid.ini",
                &format!("[Entity:E]\nFootprint.Surfaces={input}\n")
            )
            .is_err()
        );
    }
}
