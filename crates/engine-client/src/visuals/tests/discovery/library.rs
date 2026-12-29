// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn yr_visual_library_is_independent_of_unit_names_and_rule_encoding() {
    let compiled = compile_ini(
        "sample",
        r"[Locomotor:Flight]
Mode=Flight
SpeedPerTick=0.21875
PreferredHeight=2
LiftRate=0.2
[Entity:Flight]
Locomotor=Flight
[Entity:Worker]
[Entity:Guard]
[Warhead:AP]
[Warhead:ApocAP]
[Warhead:ApocAPE]
[Warhead:Battering]
[Warhead:BlimpHE]
[Warhead:DemobombWH]
[Warhead:DiskWH]
[Warhead:Electric]
[Warhead:FlakGuyWH]
[Warhead:FlakTWH]
[Warhead:FlakWH]
[Warhead:GRIZAPE]
[Warhead:GUARDWH]
[Warhead:HowitzerWH]
[Warhead:MirageWH]
[Warhead:NUKE]
[Warhead:ORCAAP]
[Warhead:PrismWarhead]
[Warhead:RHINAPE]
[Warhead:RadBeamWarhead]
[Warhead:RadSite]
[Warhead:SAFlame]
[Warhead:SAMWH]
[Warhead:Shock]
[Warhead:Super]
[Warhead:TerrorBombWH]
[Warhead:UltraAP]
[Warhead:UltraAPE]
[Warhead:Virus]
[Warhead:VirusGas]
",
    )
    .unwrap();
    let original = compiled.rules.fingerprint();
    let library = crate::visuals::VisualConfig::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("scenarios/skirmish-pack/yr-core/visuals.ini"),
    )
    .unwrap();
    let host = r#"
[Visual:Flight]
@Preset=YRAircraftStyle
Image=beag.vxl
HVA=beag.hva
[Visual:Worker]
@Preset=YRInfantryStyle
Image=engineer.shp
Sequence=Motion_YREngineer
[Visual:Guard]
@Preset=YRInfantryStyle
Image=gi.shp
Sequence=Motion_YRDeployed
[Layer:Guard:Setup]
@Preset=YRDeployStyle
Image=gi.shp
When.Replaces=Worker
[Layer:Worker:Pack]
@Preset=YRUndeployStyle
Image=gi.shp
When.Replaces=Guard
"#;
    let config = VisualConfig::compile(
        "sample",
        &format!("{PROFILE}{library}\n{host}"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let id = |n: &str| compiled.symbols.template(n).unwrap().0;
    let flight = config.definition(id("Flight")).unwrap();
    assert_eq!(flight.idle.facings, 32);
    assert!(flight.shadow);
    let seq = |n: &str| config.definition(id(n)).unwrap().infantry.as_ref().unwrap();
    assert_eq!(
        [5, 7, 8].map(|a| seq("Worker").layout(a).unwrap().start),
        [212, 228, 164]
    );
    assert_eq!(seq("Guard").layout(29).unwrap().start, 315);
    assert_eq!(config.layers(id("Guard"))[0].visual.idle.duration(), 15);
    let reverse = config.layers(id("Worker"))[0]
        .visual
        .infantry
        .as_ref()
        .unwrap();
    let ready = reverse.layout(0).unwrap();
    assert_eq!(reverse.frame(ready, 0, 1), Some(287));
    assert_eq!(reverse.frame(ready, 32768, 1), Some(279));
    assert_eq!(compiled.rules.fingerprint(), original);
}
