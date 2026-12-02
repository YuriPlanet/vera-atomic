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
    let old = compile("[CastStep:Old]\nRange=3\n").unwrap();
    assert_eq!(old.rules.cast_steps[0].input, None);
    assert_eq!(old.rules.cast_steps[0].capture_area, None);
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
fn legacy_step_filters_remain_statically_expressible() {
    let c = compile("[Tag:Block]\n[Tag:Guide]\n[Filter:Destination]\n[CastStep:Legacy]\nTargetFilter=Destination\nRange=3\nInhibitorFilter=Filter_HasTag(Block)\nGuideFilter=Filter_HasTag(Guide)\n").unwrap();
    let step = &c.rules.cast_steps[0];
    assert!(step.target_filter.is_some());
    assert_eq!(step.range, Some(3));
    assert!(step.inhibitor_filter.is_some());
    assert!(step.guide_filter.is_some());
}
