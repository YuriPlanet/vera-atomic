// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#[test]
fn documented_contact_configuration_compiles() {
    let manual = include_str!("../../../docs/manual/03-movement-and-map.md").replace("\r\n", "\n");
    let section = manual.split("碾压可以用同一机制组合").nth(1).unwrap();
    let ini = section
        .split("```ini\n")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    engine_schema::compile_ini("movement-manual.ini", ini).unwrap();
}

#[test]
fn removed_contact_fields_are_rejected() {
    for ini in [
        "[Tag:Target]\n[Locomotor:Move]\nMode=Ground\nCrushTags=Target\n",
        "[Filter:F]\n[Locomotor:Move]\nMode=Ground\nCrushFilter=F\n",
        "[Pathfinding]\nCrushableCost=1\n",
    ] {
        assert!(engine_schema::compile_ini("removed-contact.ini", ini).is_err());
    }
}
