// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{IniLayer, compile_ini, compile_layers};

#[test]
fn composite_air_impact_fixture_compiles() {
    compile_ini(
        "amphibious-composite.ini",
        include_str!("../../engine-net/tests/fixtures/amphibious-composite.ini"),
    )
    .unwrap();
}

#[test]
fn client_control_area_fixture_compiles_with_demo() {
    compile_layers(&[
        IniLayer {
            name: "demo.ini",
            text: include_str!("../../engine-client/src/app/session/demo.ini"),
        },
        IniLayer {
            name: "rts-controls.ini",
            text: include_str!("../../engine-client/tests/fixtures/rts-controls.ini"),
        },
    ])
    .unwrap();
}

#[test]
fn sandbox_retail_projectile_area_fixture_compiles() {
    let files = [
        (
            "common.ini",
            include_str!("../../engine-client/scenarios/yr-sandbox/rules/common.ini"),
        ),
        (
            "units.ini",
            include_str!("../../engine-client/scenarios/yr-sandbox/rules/units.ini"),
        ),
        (
            "combat.ini",
            include_str!("../../engine-client/scenarios/yr-sandbox/rules/combat.ini"),
        ),
        (
            "base.ini",
            include_str!("../../engine-client/scenarios/yr-sandbox/rules/base.ini"),
        ),
        (
            "economy.ini",
            include_str!("../../engine-client/scenarios/yr-sandbox/rules/economy.ini"),
        ),
        (
            "console.ini",
            include_str!("../../engine-client/scenarios/yr-sandbox/rules/console.ini"),
        ),
        (
            "yr-retail.ini",
            include_str!("../../engine-client/scenarios/yr-sandbox/rules/yr-retail.ini"),
        ),
    ];
    let layers: Vec<_> = files
        .into_iter()
        .map(|(name, text)| IniLayer { name, text })
        .collect();
    compile_layers(&layers).unwrap();
}
