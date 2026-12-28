// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_client::visuals::VisualConfig;
use engine_schema::{RuleSources, compile_layers};
use std::path::{Path, PathBuf};

fn pack() -> (PathBuf, engine_schema::Compilation) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&root.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    (root, compiled)
}

#[test]
fn hind_pack_keeps_ten_seats_and_one_independent_sling_with_visual() {
    let (root, compiled) = pack();
    let hind_id = compiled.symbols.template("HIND").unwrap();
    let hind = &compiled.rules.templates()[hind_id.0 as usize];
    assert_eq!(hind.container_capacity, Some(10));
    assert_eq!(hind.container_size_limit, Some(2));
    assert!(hind.nested_fire);
    let sling = hind.sling.as_ref().expect("HIND sling definition");
    assert_eq!(sling.capacity, 1);
    assert_eq!(sling.size_limit, 6);
    assert_eq!(sling.range, 2);
    assert_eq!(sling.offset, (0, 0, 0));
    let vehicle = compiled.symbols.tag("Transport_VehiclePassenger").unwrap();
    assert!(sling.require_tags.contains(&vehicle));
    let carrier = compiled.symbols.tag("Transport_TroopCarrier").unwrap();
    assert!(hind.tags.contains(&carrier));
    for name in [
        "Ability_PickUpSling",
        "Ability_ExitCarrier",
        "Ability_ExitSling",
        "Ability_ExitPassengers",
    ] {
        let ability = compiled.symbols.ability(name).unwrap();
        assert!(hind.abilities.contains(&ability), "{name}");
        assert!(
            compiled
                .symbols
                .iter()
                .any(|item| item.kind == engine_schema::RuleKind::UiButton && item.name == name),
            "{name}"
        );
    }
    let visuals = VisualConfig::read(root.join("visuals.ini")).unwrap();
    let config = VisualConfig::compile_for_theater(
        "visuals.ini",
        &visuals,
        &compiled.rules,
        &compiled.symbols,
        Some("TEMPERATE"),
    )
    .unwrap();
    assert_eq!(config.definition(hind_id.0).unwrap().image, "hind.vxl");
}
