// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    SearchClosure, compile_ini,
    vrules::{StripMode, export_runtime_rules, read_runtime_rules},
};

#[test]
fn ini_closure_defaults_and_runtime_rules_roundtrip() {
    for (text, expected) in [
        ("", SearchClosure::WriteOnce),
        (
            "[Pathfinding]\nSearchClosure=WriteOnce\n",
            SearchClosure::WriteOnce,
        ),
        ("[Pathfinding]\nSearchClosure=Exact\n", SearchClosure::Exact),
        (
            "[Pathfinding]\nSearchClosure=ExpandOnce\n",
            SearchClosure::ExpandOnce,
        ),
    ] {
        let compiled = compile_ini("closure.ini", text).unwrap();
        assert_eq!(compiled.rules.pathfinding.search_closure, expected);
        let bytes = export_runtime_rules(&compiled, StripMode::All).unwrap();
        let decoded = read_runtime_rules(&bytes).unwrap();
        assert_eq!(decoded.rules.pathfinding.search_closure, expected);
        assert_eq!(decoded.rules.to_bytes(), compiled.rules.to_bytes());
    }
    assert!(compile_ini("invalid.ini", "[Pathfinding]\nSearchClosure=Closed\n").is_err());
}

#[test]
fn congestion_budget_percentage_is_checked_and_roundtrips() {
    for value in [0, 1, 25, 99, 100] {
        let ini = format!("[Pathfinding]\nRouteAroundSearchBudget={value}\n");
        let compiled = compile_ini("budget.ini", &ini).unwrap();
        assert_eq!(compiled.rules.pathfinding.route_around_search_budget, value);
        let bytes = export_runtime_rules(&compiled, StripMode::All).unwrap();
        let decoded = read_runtime_rules(&bytes).unwrap();
        assert_eq!(decoded.rules.pathfinding.route_around_search_budget, value);
    }
    let defaults = compile_ini("default.ini", "").unwrap();
    assert_eq!(defaults.rules.pathfinding.route_around_search_budget, 25);
    for value in ["-1", "101", "65536", "invalid"] {
        let ini = format!("[Pathfinding]\nRouteAroundSearchBudget={value}\n");
        let errors = compile_ini("budget.ini", &ini).unwrap_err();
        assert!(errors.iter().any(|error| error.line == 2), "{value}");
    }
    let mut invalid = (*defaults.rules).clone();
    invalid.pathfinding.route_around_search_budget = 101;
    assert_eq!(
        invalid.pathfinding.invalid_runtime_field(),
        Some("RouteAroundSearchBudget")
    );
}
