// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::fx::{CueKind, Point, Pose};

#[test]
fn sweeps_require_a_matching_laser_and_divisible_charge_window() {
    let rules = compile_ini(
        "r",
        "[Entity:Hub]\nAbilities=Ray\n[Ability:Ray]\nChargeTime=16\n",
    )
    .unwrap();
    let compile = |v: &str| VisualConfig::compile("v", v, &rules.rules, &rules.symbols);
    let input = "[BeamVisual:Red]\nKind=Laser\nInnerColor=FF1100\n[Visual:Hub]\nKind=SHP\nImage=t.shp\nPalette=x.pal\nFireEffect.Ray=Red\nChargeArc.Ray=240,8\n";
    compile(input).unwrap();
    for (from, to) in [
        ("240,8", "0,8"),
        ("240,8", "240,3"),
        ("240,8", "240,1"),
        ("ChargeArc.Ray", "ChargeArc.Other"),
        ("FireEffect.Ray=Red", ""),
        ("Kind=Laser\nInnerColor=FF1100", "Kind=Electric"),
        ("Kind=Laser", "Kind=Laser\nDelay=1"),
    ] {
        assert!(compile(&input.replace(from, to)).is_err(), "{to}");
    }
}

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
        burst_index: 0,
        port: None,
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
    let dynamic = compile(&text.replace(
        "Segments=8",
        "SpacingLeptons=10\nWavelengthLeptons=180\nCycles=2",
    ))
    .unwrap()
    .beam(&cue)
    .unwrap();
    assert_eq!(
        (dynamic.spacing, dynamic.wavelength, dynamic.cycles),
        (10, 180, 2)
    );
    assert_eq!(
        (ray.ticks, ray.ground_radius, ray.ground_ticks),
        (15, 2, 30)
    );
    for (from, to) in [
        ("FireEffect.Gun=Ray", "FireEffect.Other=Ray"),
        ("FireEffect.Gun=Ray", "FireEffect.Gun=Missing"),
        ("Segments=8", "Segments=0"),
        ("Segments=8", "Segments=8\nSpacingLeptons=10"),
        ("Segments=8", "SpacingLeptons=0"),
        ("Segments=8", "WavelengthLeptons=0"),
        ("Segments=8", "Cycles=33"),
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

#[test]
fn discharge_requires_explicit_assist_action_valid_strip_and_public_predicate() {
    let rules=compile_ini("rules.ini","[Entity:Actor]\nAbilities=Link\n[Ability:Link]\nChargeTime=2\n[Condition:Boost]\nOp=Cond_ValueGTE(Contributors(Self),1)\n").unwrap();
    let ini = "[Sequence:Body]
Action.Ready.Start=0
Action.FireUp.Start=8
Action.FireUp.Frames=6
Action.FireUp.Stride=6
[Visual:Actor]
Kind=SHP
Image=test.shp
Palette=x.pal
Sequence=Body
FireFLH.Link=100,-25,135
FireFacing.Link=Aim
AssistAction.Link=Fire
ChargeAction=Link
AssistEffect.Link=Arc
[BeamVisual:Arc]
Kind=Electric
Fade=no
Width=1
Color=5050FC
CoreColor=FCFCFC
ForkColor=1010AA
AlternateWhen=Boost
AlternateColor=FCFC54
Strands=3
Displacement=23
SpacingLeptons=64
Coupling=102
Ticks=17
StartDelay=2
Light.Size=15
Light.Curve=5,45,63,55,47,39,31,23,15,7

";
    let parse = |s: &str| VisualConfig::compile("visuals.ini", s, &rules.rules, &rules.symbols);
    let arc = parse(ini).unwrap().beam_styles["arc"];
    assert_eq!(
        (arc.width, arc.ticks, arc.delay, arc.fade),
        (1, 17, 2, false)
    );
    assert_eq!(arc.fork, [16, 16, 170]);
    assert_eq!(&arc.contact[..11], &[2, 11, 15, 13, 12, 10, 8, 6, 4, 2, 0]);
    for (from, to) in [
        ("Light.Size=15", "Light.Size=0"),
        ("Light.Curve=5", "Light.Curve=65"),
        ("Light.Curve=5", "Light.Curve=,,,,,5"),
        ("Ticks=17", "Ticks=9"),
        ("Light.Size=15", "Light.Size=64"),
        ("Light.Size=15\n", ""),
        ("SpacingLeptons=64", "SpacingLeptons=0"),
        ("Displacement=23", "Displacement=129"),
        ("Coupling=102", "Coupling=256"),
        ("StartDelay=2", "StartDelay=121"),
        ("AssistAction.Link=Fire", "AssistAction.Link=Move"),
        ("AssistAction.Link", "AssistAction.Unmounted"),
        ("AlternateWhen=Boost", "AlternateWhen=Missing"),
        ("AlternateColor=FCFC54\n", ""),
        ("FireFacing.Link=Aim", "FireFacing.Link=Invalid"),
        ("Kind=Electric", "Kind=Radiation"),
        ("Kind=Electric", "Kind=Electric\nSegments=10"),
        ("ChargeAction=Link", "ChargeAction=Absent"),
    ] {
        assert!(parse(&ini.replace(from, to)).is_err(), "accepted {to}");
    }
}
