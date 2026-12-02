// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::{RuleKind, compile_ini};

#[test]
fn cached_and_deferred_validation_preserve_errors_and_budget_for_both_contexts() {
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
    for &button in &buttons {
        for context in [UiButtonContext::House, UiButtonContext::Entity(entity)] {
            let index = usize::from(matches!(context, UiButtonContext::Entity(_)));
            let cached = sim.ui_button_validation.0[button.0 as usize][index];
            assert!(matches!(cached, CachedUiValidation::Ready { .. }));
            for amount in 0..=100 {
                let mut cached_budget = amount;
                let actual = sim.observe_ui_button(HouseId(0), context, button, &mut cached_budget);
                sim.ui_button_validation.0[button.0 as usize][index] = CachedUiValidation::Deferred;
                let mut fallback_budget = amount;
                let expected =
                    sim.observe_ui_button(HouseId(0), context, button, &mut fallback_budget);
                sim.ui_button_validation.0[button.0 as usize][index] = cached;
                assert_eq!(
                    (actual, cached_budget),
                    (expected, fallback_budget),
                    "button {button:?}, context {context:?}, budget {amount}"
                );
            }
        }
    }
    sim.ui_button_validation = UiButtonValidationCache::with_budget(&sim.rules, 0);
    assert!(
        sim.ui_button_validation
            .0
            .iter()
            .flatten()
            .all(|entry| matches!(entry, CachedUiValidation::Deferred))
    );
    assert!(
        sim.observe_ui_button(
            HouseId(0),
            UiButtonContext::Entity(entity),
            buttons[0],
            &mut 100
        )
        .unwrap()
        .visible
    );
    assert_eq!(sim.state_hash(), hash);
}
