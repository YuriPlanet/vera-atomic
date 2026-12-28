// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::sidebar::TacticalAbility;

#[test]
fn skirmish_pack_hind_sling_and_exit_controls_bind_to_orders_buttons() {
    let (compiled, path) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let sidebar = Sidebar::new(
        SidebarConfig::compile(
            "sidebar.ini",
            &crate::ini::read_bundle(&path.join("sidebar.ini"), 1024 * 1024).unwrap(),
            &compiled.rules,
            s,
        )
        .unwrap(),
    );
    let orders = sidebar.panel_id("Panel_Orders").unwrap();
    let button = |name: &str| {
        UiButtonId(
            s.iter()
                .find(|item| item.kind == RuleKind::UiButton && item.name == name)
                .unwrap()
                .id,
        )
    };
    for name in [
        "Ability_PickUpSling",
        "Ability_ExitCarrier",
        "Ability_ExitSling",
        "Ability_ExitPassengers",
    ] {
        assert_eq!(
            sidebar.canvas_button_ability(orders, button(name)),
            s.ability(name),
            "{name} should run its named ability from Orders"
        );
    }
    let deploy = sidebar.tactical_bindings(TacticalAbility::Deploy);
    assert!(deploy.contains(&(
        button("Ability_ExitCarrier"),
        s.ability("Ability_ExitCarrier").unwrap()
    )));
    assert!(
        !deploy
            .iter()
            .any(|&(_, ability)| ability == s.ability("Ability_PickUpSling").unwrap())
    );
    for name in ["Ability_ExitSling", "Ability_ExitPassengers"] {
        assert!(
            !deploy
                .iter()
                .any(|&(_, ability)| ability == s.ability(name).unwrap())
        );
    }
}
