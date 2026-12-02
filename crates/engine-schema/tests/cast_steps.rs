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
    assert_eq!(source.capture_area, Some(SearchAreaId(0)));
    assert_eq!(
        c.rules.cast_steps[1].effects,
        [EffectOp::Relocate(
            ActorSelector::TargetGroup,
            DestinationSelector::TargetCell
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
