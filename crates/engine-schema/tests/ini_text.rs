// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::compile_ini;

#[test]
fn rules_keep_comment_line_number_and_bom_policy() {
    let parsed = compile_ini("rules.ini", "; comment\n[Tag:Ready] ; comment\n").unwrap();
    assert!(parsed.symbols.tag("Ready").is_some());

    let diagnostics = compile_ini("rules.ini", "\u{feff}[Tag:Ready]\n").unwrap_err();
    assert!(diagnostics.iter().any(|d| {
        d.source == "rules.ini" && d.line == 1 && d.message == "key outside a section"
    }));

    let diagnostics = compile_ini("rules.ini", "[Tag:Ready]\nNoEquals\n").unwrap_err();
    assert!(diagnostics.iter().any(|d| {
        d.source == "rules.ini"
            && d.section == "Tag:Ready"
            && d.line == 2
            && d.message == "expected key=value"
    }));
}
