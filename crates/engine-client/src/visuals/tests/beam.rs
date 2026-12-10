// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::fx::{CueKind, Point, Pose};

#[test]
fn named_beam_styles_bind_only_mounted_abilities_and_validate() {
    let rules = compile_ini(
        "rules.ini",
        "[Entity:Tank]\nAbilities=Gun\n[Ability:Gun]\n[Ability:Other]\n",
    )
    .unwrap();
    let text = "[BeamVisual:Ray]\nKind=Radiation\nColor=00FF00\nCoreColor=FFFFFF\nTicks=15\nSegments=8\nWidth=2\nAmplitude=16\nGroundRadius=2\nGroundTicks=30\nGroundColor=00C000\nGroundOpacity=40\n[Visual:Tank]\nKind=SHP\nImage=x.shp\nPalette=x.pal\nFireEffect.Gun=Ray\n";
    let compile =
        |value: &str| VisualConfig::compile("visuals.ini", value, &rules.rules, &rules.symbols);
    let config = compile(text).unwrap();
    let template = rules.symbols.template("Tank").unwrap().0;
    let ability = rules
        .symbols
        .iter()
        .find(|s| s.name == "Gun" && s.kind == engine_schema::RuleKind::Ability)
        .unwrap()
        .id;
    let pose = Pose {
        position: Point { x: 0, y: 0, z: 0 },
        layer: Layer::Ground,
        surface_id: 0,
    };
    let cue = CueKind::WeaponFired {
        source: Handle(1),
        source_template: template,
        ability,
        source_pose: pose,
        facing: 0,
        target: None,
        aim: pose,
    };
    let ray = config.beam(&cue).unwrap();
    assert_eq!(ray.kind, crate::visuals::BeamKind::Radiation);
    assert_eq!(
        (ray.ticks, ray.ground_radius, ray.ground_ticks),
        (15, 2, 30)
    );
    for (from, to) in [
        ("FireEffect.Gun=Ray", "FireEffect.Other=Ray"),
        ("FireEffect.Gun=Ray", "FireEffect.Gun=Missing"),
        ("Segments=8", "Segments=0"),
        ("Width=2", "Width=17"),
        ("GroundRadius=2", "GroundRadius=0"),
        ("Kind=Radiation", "Kind=Electric"),
        ("FireEffect.Gun=Ray", "FireEffect.Gun=Ray\nFireBeam.Gun=yes"),
    ] {
        assert!(compile(&text.replace(from, to)).is_err(), "{from} -> {to}");
    }
}

#[test]
fn electric_strands_and_laser_colors_are_explicit_and_kind_checked() {
    let rules = compile_ini("rules.ini", "[Entity:Tank]\n").unwrap();
    let compile =
        |text: &str| VisualConfig::compile("visuals.ini", text, &rules.rules, &rules.symbols);
    let electric = "[BeamVisual:Arc]\nKind=Electric\nColor=20A0FF\nCoreColor=FFFFFF\nStrands=5\n";
    let config = compile(electric).unwrap();
    assert_eq!(config.beam_styles["arc"].strands, 5);
    assert_eq!(
        compile(&electric.replace("Strands=5\n", ""))
            .unwrap()
            .beam_styles["arc"]
            .strands,
        3
    );
    assert!(compile(&electric.replace("Strands=5", "Strands=9")).is_err());
    let laser = "[BeamVisual:Ray]\nKind=Laser\nInnerColor=FFFFFF\nOuterColor=FF0080\nOuterSpread=103000\nWidth=4\n";
    let config = compile(laser).unwrap();
    let style = config.beam_styles["ray"];
    assert_eq!(
        (style.core, style.color, style.spread),
        ([255; 3], [255, 0, 128], [16, 48, 0])
    );
    assert!(compile(&format!("{laser}Color=FF0000\n")).is_err());
    assert!(compile(&format!("{laser}Strands=2\n")).is_err());
    assert!(compile(&format!("{electric}OuterColor=FF0000\n")).is_err());
}
