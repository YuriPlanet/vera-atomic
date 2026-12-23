// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{AutoSearchOrigin, CastInput, TriggerMode, compile_ini};

#[test]
fn trigger_modes_are_a_canonical_nonempty_set() {
    let compile = |mode: &str| {
        compile_ini("modes.ini", &format!("[Ability:A]\nTriggerMode={mode}\n")).unwrap()
    };
    let active = compile("Active");
    let auto = compile("Auto");
    let both = compile("Active,Auto");
    let reverse = compile("Auto, Active");
    assert_eq!(
        active.rules.abilities[0].activation.triggers,
        Some(TriggerMode::ACTIVE)
    );
    assert_eq!(
        auto.rules.abilities[0].activation.triggers,
        Some(TriggerMode::AUTO)
    );
    let modes = both.rules.abilities[0].activation.triggers.unwrap();
    assert!(modes.allows_active() && modes.allows_auto());
    assert_eq!(modes, TriggerMode::ACTIVE | TriggerMode::AUTO);
    assert_eq!(both.rules.to_bytes(), reverse.rules.to_bytes());
    assert_eq!(both.rules.fingerprint(), reverse.rules.fingerprint());
}

#[test]
fn trigger_mode_errors_point_to_the_field() {
    for mode in [
        "",
        "Active,",
        ",Auto",
        "Active,,Auto",
        "Active,Active",
        "Auto,Auto",
        "Passive",
        "ActiveOrAuto",
    ] {
        let errors =
            compile_ini("modes.ini", &format!("[Ability:A]\nTriggerMode={mode}\n")).unwrap_err();
        assert!(
            errors.iter().any(|error| {
                error.source == "modes.ini" && error.section == "Ability:A" && error.line == 2
            }),
            "missing field diagnostic for {mode:?}"
        );
    }
}

#[test]
fn automatic_selection_area_and_capture_area_are_independent() {
    let ini = "[SearchArea:Capture]\nRadius=2\n\
               [SearchArea:Pick]\nRadius=3\n\
               [Ability:A]\nTriggerMode=Active,Auto\nCastSteps=First,Second\n\
               [CastStep:First]\nInput=Entity\nCaptureArea=Capture\nAutoSearchArea=Pick\n\
               [CastStep:Second]\nInput=Cell\nAutoSearchArea=Pick\nAutoSearchOrigin=Previous\n";
    let compiled = compile_ini("auto.ini", ini).unwrap();
    let ability = &compiled.rules.abilities[0];
    let first = &compiled.rules.cast_steps[ability.cast_steps[0].0 as usize];
    let second = &compiled.rules.cast_steps[ability.cast_steps[1].0 as usize];
    assert_eq!(first.input, Some(CastInput::Entity));
    assert_ne!(first.capture.area(), first.auto_search_area);
    assert_eq!(first.auto_search_origin, None);
    assert_eq!(second.input, Some(CastInput::Cell));
    assert_eq!(second.auto_search_origin, Some(AutoSearchOrigin::Previous));
}

#[test]
fn automatic_search_reports_malformed_fields_and_missing_previous_input() {
    let cases = [
        (
            "[CastStep:S]\nAutoSearchOrigin=Self\n",
            "CastStep:S",
            2,
            "requires AutoSearchArea",
        ),
        (
            "[SearchArea:A]\nRadius=1\n[CastStep:S]\nAutoSearchArea=A\n",
            "CastStep:S",
            4,
            "requires Input",
        ),
        (
            "[CastStep:S]\nInput=Entity\nAutoSearchArea=Missing\n",
            "CastStep:S",
            3,
            "unknown",
        ),
        (
            "[SearchArea:A]\nRadius=1\n[CastStep:S]\nInput=Cell\nAutoSearchArea=A\nAutoSearchOrigin=Elsewhere\n",
            "CastStep:S",
            6,
            "invalid",
        ),
        (
            "[SearchArea:A]\nRadius=1\n[CastStep:S]\nInput=Cell\nAutoSearchArea=A\nAutoSearchOrigin=Previous\n[Ability:A]\nCastSteps=S\n",
            "Ability:A",
            8,
            "requires an earlier CastStep",
        ),
    ];
    for (ini, section, line, message) in cases {
        let errors = compile_ini("invalid.ini", ini).unwrap_err();
        assert!(
            errors.iter().any(|error| {
                error.section == section && error.line == line && error.message.contains(message)
            }),
            "missing diagnostic for {ini:?}: {errors:?}"
        );
    }
}
