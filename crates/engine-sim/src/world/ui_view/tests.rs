// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::{RuleKind, compile_ini};

#[test]
fn cached_button_validation_keeps_context_errors_and_charges_successful_queries() {
    let ini = "[Entity:Unit]\n[Condition:Yes]\nOp=Cond_Always\n\
        [Condition:No]\nNot=Yes\n[Condition:Either]\nAny=Yes,No\n\
        [Condition:Wide]\nAll=Either,Either,Either\n\
        [Condition:Missing]\nOp=Cond_EntityAlive(Source)\n\
        [Condition:Mixed]\nAny=Yes,Missing\n\
        [UiButton:A]\nVisibleCondition=Wide\n[UiButton:B]\nVisibleCondition=Mixed\n\
        [UiButton:C]\nVisibleCondition=Cond_EntityAlive(Self)\n";
    let c = compile_ini("ui-cache.ini", ini).unwrap();
    let template = c.symbols.template("Unit").unwrap();
    let buttons: Vec<_> = c
        .symbols
        .iter()
        .filter(|s| s.kind == RuleKind::UiButton)
        .map(|s| UiButtonId(s.id))
        .collect();
    let mut sim = Sim::new(c.rules, 1);
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(0),
            y: SimFixed::from_bits(0),
        },
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    let hash = sim.state_hash();
    let cache = &sim.ui_button_validation;
    for &button in &buttons {
        let def = &sim.rules.ui_buttons[button.0 as usize];
        for index in 0..2 {
            let supports =
                |condition| Sim::ui_condition_supported(&sim.rules, condition, index != 0);
            for available in 0..=100 {
                let mut expected = available;
                let result = conditions::supported_list_bounded(
                    &sim.rules,
                    &def.visible_conditions,
                    &mut expected,
                    &supports,
                )
                .and_then(|()| {
                    conditions::supported_list_bounded(
                        &sim.rules,
                        &def.enabled_conditions,
                        &mut expected,
                        &supports,
                    )
                });
                let mut remaining = available;
                let cached = cache.buttons[button.0 as usize][index]
                    .charge(&sim.rules, &cache.conditions[index], &mut remaining)
                    .map(|_| ());
                assert_eq!((cached, remaining), (result, expected));
            }
        }
    }
    let unit = UiButtonContext::Entity(entity);
    let mut budget = 100;
    let observe = |context, button, budget: &mut usize| {
        sim.observe_ui_button(HouseId(0), context, buttons[button], budget)
            .map(|button| button.visible && button.enabled)
    };
    assert_eq!(observe(unit, 0, &mut budget), Ok(true));
    assert!(budget < 100);
    assert_eq!(
        observe(unit, 1, &mut 100),
        Err(UiObservationError::Unsupported)
    );
    assert_eq!(
        observe(UiButtonContext::House, 2, &mut 100),
        Err(UiObservationError::Unsupported)
    );
    assert_eq!(observe(unit, 2, &mut 2), Ok(true));
    let mut insufficient = 1;
    assert_eq!(
        observe(unit, 0, &mut insufficient),
        Err(UiObservationError::BudgetExceeded)
    );
    assert_eq!(insufficient, 0);
    assert_eq!(sim.state_hash(), hash);
}

#[test]
fn unrelated_button_roots_share_the_same_deep_condition_profile() {
    use std::cell::Cell;
    use std::fmt::Write;
    let mut ini = "[Condition:C0]\nOp=Cond_Always\n".to_owned();
    for i in 1..=14 {
        writeln!(
            ini,
            "[Condition:C{i}]\nAll=C{previous},C{previous}",
            previous = i - 1
        )
        .unwrap();
    }
    for i in 0..512 {
        writeln!(
            ini,
            "[Condition:W{i}]\nAll=C14\n[UiButton:B{i}]\nVisibleCondition=W{i}"
        )
        .unwrap();
    }
    let rules = compile_ini("wide-ui.ini", &ini).unwrap().rules;
    let mut cache = conditions::UiConditions::new(rules.conditions.len());
    let calls = Cell::new(0);
    for (index, def) in rules.ui_buttons.iter().enumerate() {
        let check = cache.button(
            &rules,
            [&def.visible_conditions, &def.enabled_conditions],
            |_| {
                calls.set(calls.get() + 1);
                true
            },
        );
        assert_eq!(check.charge(&rules, &cache, &mut 100_000), Ok(65_536));
        if index == 0 {
            let mut expected = 16_383;
            let result = conditions::supported_list_bounded(
                &rules,
                &def.visible_conditions,
                &mut expected,
                &|_| true,
            );
            let mut remaining = 16_383;
            let cached = check.charge(&rules, &cache, &mut remaining).map(|_| ());
            assert_eq!((cached, remaining), (result, expected));
        }
    }
    assert_eq!(calls.get(), 1);
}
