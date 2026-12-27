// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::{RuleSources, compile_layers};
use std::path::Path;

#[test]
fn skirmish_pack_schp_deploy_binds_reverse_shadow_and_fixed_rate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&root.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let visuals = VisualConfig::read(root.join("visuals.ini")).unwrap();
    let config = VisualConfig::compile_for_theater(
        "visuals.ini",
        &visuals,
        &compiled.rules,
        &compiled.symbols,
        Some("TEMPERATE"),
    )
    .unwrap();
    let schp = compiled.symbols.template("SCHP").unwrap();
    let ground = compiled.symbols.template("SCHP_FormDeployed").unwrap();
    let packing = compiled.symbols.tag("Weapon_Packing").unwrap();
    let air = config.definition(schp.0).unwrap();
    assert_eq!(air.image, "schp.vxl");
    assert_eq!(air.shadow_index, 2);
    let body = config.definition(ground.0).unwrap();
    assert_eq!(body.image, "schd.vxl");
    assert_eq!(body.shadow_index, 0);
    assert!(body.shadow);
    let layer = config
        .layers(ground.0)
        .iter()
        .find(|layer| layer.visual.image == "schpdepl.shp")
        .expect("SCHP_FormDeployed deploy layer");
    assert!(layer.visual.shadow);
    assert!(layer.state.replace_body);
    assert_eq!(layer.state.replaces, Some(schp));
    assert_eq!(
        layer.state.playback,
        crate::visuals::config::building::Playback::OnceThenHide
    );
    let reverse = config
        .layers(ground.0)
        .iter()
        .find(|l| l.state.playback == crate::visuals::config::building::Playback::Reverse)
        .unwrap();
    assert_eq!(reverse.state.tag, Some(packing));
    assert_eq!(reverse.visual.image, layer.visual.image);
    assert!(reverse.visual.shadow);
    assert_eq!(reverse.visual.idle.frames, layer.visual.idle.frames);
    let idle = layer.visual.idle;
    assert_eq!(
        (idle.start, idle.frames, idle.ticks_per_frame),
        (0, 11, 1),
        "22-frame SHP has 11 body frames plus 11 paired shadow frames; artmd Rate=100 plays at fixed one-tick cadence"
    );
    assert_eq!(idle.max_frame(false), Some(10));
}
