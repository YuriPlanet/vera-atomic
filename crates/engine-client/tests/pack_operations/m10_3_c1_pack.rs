// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_client::visuals::VisualConfig;
use engine_schema::{MuzzleOffset, RuleSources, compile_layers};
use std::path::{Path, PathBuf};

const LEPTON: i64 = 1 << 24;

fn pack() -> (PathBuf, engine_schema::Compilation) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&root.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    (root, compiled)
}

#[test]
fn schp_pack_keeps_authored_muzzles_and_shared_identity_fields() {
    let (root, compiled) = pack();
    let schp = compiled.symbols.template("SCHP").unwrap();
    let ground = compiled.symbols.template("SCHPDEPL").unwrap();
    let air = &compiled.rules.templates()[schp.0 as usize];
    let deployed = &compiled.rules.templates()[ground.0 as usize];
    assert_eq!(air.muzzle, MuzzleOffset::Body((0, 0, 50 * LEPTON)));
    // The deployed cannon rotates on its aim axis. Adding a hull offset here
    // would apply the siege muzzle twice.
    assert_eq!(deployed.muzzle, MuzzleOffset::Center);
    for shell in ["Round160mm", "Round160mmE"] {
        let id = compiled.symbols.template(shell).unwrap();
        let motion = compiled.rules.templates()[id.0 as usize].locomotor.unwrap();
        let launch = compiled.rules.locomotors[motion.0 as usize]
            .vector_motion
            .as_ref()
            .unwrap();
        assert_eq!(launch.launch_offset, (210 * LEPTON, 0, 290 * LEPTON));
    }
    assert_eq!(air.max_hp, Some(300));
    assert_eq!(deployed.max_hp, Some(300));
    assert_eq!(air.vision_radius, 7);
    assert_eq!(deployed.vision_radius, 7);
    assert_eq!(air.armor, deployed.armor);
    // The trainable product receives the salvage ledger. Its stationary
    // form shares the authored price and rank fields, not the cargo quote.
    let price = compiled.symbols.counter("StandardPrice").unwrap();
    let rank = compiled.symbols.counter("CombatXP").unwrap();
    assert_eq!(deployed.counters, [price, rank]);
    assert_eq!(
        air.counters,
        [
            price,
            compiled.symbols.counter("CargoValue").unwrap(),
            compiled.symbols.counter("IndustrialCargo").unwrap(),
            rank,
        ]
    );
    assert!(air.locomotor.is_some());
    assert!(deployed.locomotor.is_none());
    assert_ne!(air.locomotor, deployed.locomotor);
    let visuals = VisualConfig::read(root.join("visuals.ini")).unwrap();
    let config = VisualConfig::compile_for_theater(
        "visuals.ini",
        &visuals,
        &compiled.rules,
        &compiled.symbols,
        Some("TEMPERATE"),
    )
    .unwrap();
    assert_eq!(config.definition(schp.0).unwrap().image, "schp.vxl");
    assert_eq!(config.definition(ground.0).unwrap().image, "schd.vxl");
}
