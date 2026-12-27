// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{RuleKind, compile_ini};

#[test]
fn explicit_entity_binding_propagates_to_its_implicit_tag() {
    let compiled = compile_ini(
        "rules.ini",
        "[Entity:Visible]\n@PublicBinding=yes\n[Entity:Private]\n",
    )
    .unwrap();
    for kind in [RuleKind::Entity, RuleKind::Tag] {
        assert!(
            compiled
                .symbols
                .iter()
                .any(|s| s.kind == kind && s.name == "Visible" && s.externally_bindable)
        );
        assert!(
            compiled
                .symbols
                .iter()
                .any(|s| s.kind == kind && s.name == "Private" && !s.externally_bindable)
        );
    }
}

#[test]
fn invalid_binding_flag_reports_authored_line() {
    let errors = compile_ini("rules.ini", "[Entity:Visible]\n@PublicBinding=maybe\n").unwrap_err();
    assert!(
        errors.iter().any(|e| e.source == "rules.ini"
            && e.line == 2
            && e.message.contains("@PublicBinding"))
    );
}
