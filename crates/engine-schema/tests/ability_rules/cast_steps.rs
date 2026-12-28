// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    ActorSelector, CastInput, DestinationSelector, EffectOp, IniLayer, SearchAreaId, compile_layers,
};

fn compile(text: &str) -> Result<engine_schema::RuleCompilation, Vec<engine_schema::Diagnostic>> {
    compile_layers(&[IniLayer {
        name: "cast.ini",
        text,
    }])
}

#[test]
fn cast_steps_and_relocate_preserve_typed_configuration() {
    let c = compile("[SearchArea:Area]\nRadius=3\n[CastStep:Source]\nInput=Cell\nCaptureArea=Area\n[CastStep:Target]\nInput=Cell\nEffects=Eff_Relocate(TargetGroup,TargetCell)\n").unwrap();
    let source = &c.rules.cast_steps[0];
    assert_eq!(source.input, Some(CastInput::Cell));
    assert_eq!(source.capture.area(), Some(SearchAreaId(0)));
    assert_eq!(
        c.rules.cast_steps[1].effects,
        [EffectOp::Relocate(
            ActorSelector::TargetGroup,
            DestinationSelector::TargetCell,
            engine_schema::RelocationMode::Atomic
        )]
    );
    assert_eq!(
        compile("[CastStep:Entity]\nInput=Entity\n")
            .unwrap()
            .rules
            .cast_steps[0]
            .input,
        Some(CastInput::Entity)
    );
}

#[test]
fn terrain_mismatch_requires_a_captured_group_and_acyclic_named_effect() {
    let text = "[Ability:Port]\nTriggerMode=Active\nCastSteps=Move\n[SearchArea:Area]\nRadius=1\n[CastStep:Move]\nInput=Cell\nCaptureArea=Area\nEffects=Eff_Relocate(TargetGroup,TargetCell,Available,OnTerrainMismatch=Cost)\n[Effect:Cost]\nOp=Eff_DealDamage(Target,20)\n";
    let compiled = compile(text).unwrap();
    assert!(matches!(
        compiled.rules.cast_steps[0].effects[..],
        [EffectOp::Relocate(
            ActorSelector::TargetGroup,
            DestinationSelector::TargetCell,
            engine_schema::RelocationMode::AvailableOnMismatch(engine_schema::EffectId(0))
        )]
    ));
    for invalid in [
        text.replace("CaptureArea=Area\n", ""),
        text.replace("OnTerrainMismatch=Cost", "OnTerrainMismatch=Missing"),
        text.replace("Available,", ""),
        text.replace("OnTerrainMismatch", "OnBlocked"),
        text.replace(
            "Eff_DealDamage(Target,20)",
            "Eff_Relocate(TargetGroup,TargetCell,Available,OnTerrainMismatch=Cost)",
        ),
    ] {
        assert!(compile(&invalid).is_err(), "{invalid}");
    }
}

#[test]
fn elevation_requires_positive_steps_and_radial_entity_targeting() {
    let valid = "[SearchArea:A]\nRadius=4\n[Ability:Shot]\nTriggerMode=Auto\nSearchArea=A\nRangeElevation=Planar(4,2,2)\n";
    for name in ["Planar", "Spatial"] {
        let compiled = compile(&valid.replace("Planar", name)).unwrap();
        let rule = compiled.rules.abilities[0].activation.elevation.unwrap();
        assert_eq!(
            (rule.levels, rule.increment, rule.cap, rule.spatial),
            (4, 2 << 32, 2 << 32, name == "Spatial")
        );
    }
    for invalid in [
        valid.replace("Planar", "Unknown"),
        valid.replace("4,2,2", "0,2,2"),
        valid.replace("4,2,2", "4,-1,2"),
        valid.replace("4,2,2", "4,2,65"),
        valid.replace("SearchArea=A\n", ""),
        valid.replace("Radius=4", "Radius=4\nShape=Square"),
    ] {
        assert!(compile(&invalid).is_err(), "{invalid}");
    }
    assert!(compile("[Locomotor:Drive]\nMode=Ground\nInheritFirepower=no\n").is_err());
}

#[test]
fn malformed_cast_input_and_references_are_rejected() {
    for input in [
        "[CastStep:S]\nInput=Invalid\n",
        "[CastStep:S]\nCaptureArea=Missing\n",
        "[CastStep:S]\nEffects=Eff_Relocate(TargetGroup,Missing)\n",
        "[CastStep:S]\nEffects=Eff_Relocate(Missing,TargetCell)\n",
    ] {
        assert!(compile(input).is_err(), "{input}");
    }
}

#[test]
fn unimplemented_cast_fields_are_rejected_by_the_compiler() {
    for key in ["Range=3", "InhibitorFilter=Unknown", "GuideFilter=Unknown"] {
        assert!(compile(&format!("[CastStep:Step]\n{key}\n")).is_err());
    }
}

#[test]
fn a_capture_origin_requires_an_area_an_input_and_an_earlier_selection() {
    for fields in [
        "CaptureOrigin=Previous",
        "CaptureArea=A",
        "Input=Cell\nCaptureArea=A\nCaptureOrigin=Earlier",
        "Input=Cell\nCaptureArea=A\nCaptureOrigin=Previous",
    ] {
        let ini = format!(
            "[SearchArea:A]\nRadius=1\n[Ability:B]\nCastSteps=One\n[CastStep:One]\n{fields}\n"
        );
        assert!(compile(&ini).is_err(), "{fields}");
    }
}
