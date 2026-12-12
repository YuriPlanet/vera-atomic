// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#[test]
fn solver_options_cannot_be_reintroduced_in_ini() {
    for setting in [
        "SearchClosure=Exact",
        "SearchClosure=WriteOnce",
        "SearchClosure=ExpandOnce",
        "DirectionTiebreak=yes",
        "RouteAroundSearchBudget=25",
    ] {
        let errors = engine_schema::compile_ini("removed", &format!("[Pathfinding]\n{setting}"))
            .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|d| d.line == 2 && d.message.contains("unknown key"))
        );
    }
}
