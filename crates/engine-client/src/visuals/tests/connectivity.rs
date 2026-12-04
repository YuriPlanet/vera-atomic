// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Source, entity, shp_frames};
use crate::visuals::{AssetLimits, VisualAssets, VisualConfig, VisualPose};
use engine_schema::compile_ini;
use std::collections::BTreeMap;

const VISUAL: &str = "[Visual:Wall]\nKind=SHP\nImage=wall.shp\nPalette=unit.pal\nOptional=yes\nConnectivity.Group=Wall\nConnectivity.DamageStages=3\n";

#[test]
fn validates_stages_and_all_reachable_art_before_use() {
    let rules = compile_ini("r", "[Entity:Wall]\nVitality.MaxHP=100\n").unwrap();
    let wall = rules.symbols.template("Wall").unwrap().0;
    let config = VisualConfig::compile("v", VISUAL, &rules.rules, &rules.symbols).unwrap();
    assert!(config.validate_damage_stages(&[(wall, 3)]).is_ok());
    assert!(config.validate_damage_stages(&[(wall, 2)]).is_err());
    let source = |count| {
        Source(BTreeMap::from([
            ("wall.shp".into(), shp_frames(&vec![[1, 1]; count])),
            ("unit.pal".into(), vec![10; 768]),
        ]))
    };
    assert!(VisualAssets::load(&config, &source(47), AssetLimits::default()).is_err());
    let mut assets = VisualAssets::load(&config, &source(48), AssetLimits::default()).unwrap();
    let e = entity(wall, false);
    assert!(
        assets
            .resolve_frame(&config, &e, VisualPose::Connectivity { index: 47 })
            .is_ok()
    );
    assert!(
        assets
            .resolve_frame(&config, &e, VisualPose::Connectivity { index: 48 })
            .is_err()
    );
    let missing =
        VisualAssets::load(&config, &Source(BTreeMap::new()), AssetLimits::default()).unwrap();
    assert!(!missing.has_template(wall));
    let malformed = Source(BTreeMap::from([
        ("wall.shp".into(), vec![1]),
        ("unit.pal".into(), vec![10; 768]),
    ]));
    assert!(VisualAssets::load(&config, &malformed, AssetLimits::default()).is_err());
}

#[test]
fn rejects_invalid_connectivity_configuration() {
    let rules = compile_ini("r", "[Entity:Wall]\nFootprint=Rect(2,1)\n").unwrap();
    assert!(VisualConfig::compile("v", VISUAL, &rules.rules, &rules.symbols).is_err());
    let rules = compile_ini("r", "[Entity:Wall]\n").unwrap();
    for text in [
        VISUAL.replace("DamageStages=3", "DamageStages=0"),
        VISUAL.replace("Connectivity.Group=Wall\n", ""),
        VISUAL.replace("Kind=SHP", "Kind=VXL\nHVA=x.hva"),
    ] {
        assert!(VisualConfig::compile("v", &text, &rules.rules, &rules.symbols).is_err());
    }
}

#[test]
fn optional_template_is_absent_only_when_the_rules_lack_its_name() {
    let ordinary = compile_ini("r", "[Entity:Wall]\n").unwrap();
    let optional =
        "[OptionalVisual:RetailTree]\nKind=SHP\nImage=tree.tem\nPalette=iso.pal\nOptional=yes\n";
    assert!(VisualConfig::compile("v", optional, &ordinary.rules, &ordinary.symbols).is_ok());
    assert!(
        VisualConfig::compile(
            "v",
            &optional.replace("OptionalVisual:", "Visual:"),
            &ordinary.rules,
            &ordinary.symbols
        )
        .is_err()
    );
    let retail = compile_ini("r", "[Entity:RetailTree]\n").unwrap();
    let config = VisualConfig::compile("v", optional, &retail.rules, &retail.symbols).unwrap();
    let id = retail.symbols.template("RetailTree").unwrap().0;
    assert!(config.definition(id).is_some());
    assert!(
        VisualConfig::compile(
            "v",
            &optional.replace("Kind=SHP", "Kind=WRONG"),
            &retail.rules,
            &retail.symbols
        )
        .is_err()
    );
    assert!(config.validate_damage_stages(&[(id, 3)]).is_err());
}
