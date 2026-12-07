// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{PassageDecision, PassageRelation, PassageVisibility, compile_ini};

#[test]
fn ordered_passage_matrix_is_typed_and_resolves_tags() {
    let ini = "[Pathfinding]\nPassageRules=Rule(Mover,Gate,Self,Visible,Prospective(4)),Rule(Any,Gate,Enemy,Hidden,Cost(0)),Rule(Any,Any,Any,Any,Block)\n[Tag:Mover]\n[Tag:Gate]\n";
    let compiled = compile_ini("passage.ini", ini).unwrap();
    let rules = &compiled.rules.pathfinding.passage_rules;
    assert_eq!(rules.len(), 3);
    assert_eq!(rules[0].mover_tag, compiled.symbols.tag("Mover"));
    assert_eq!(rules[0].occupant_tag, compiled.symbols.tag("Gate"));
    assert_eq!(rules[0].relation, PassageRelation::SameHouse);
    assert_eq!(rules[0].visibility, PassageVisibility::Visible);
    assert_eq!(rules[0].decision, PassageDecision::Prospective(4));
    assert_eq!(rules[1].decision, PassageDecision::Cost(0));
    assert_eq!(rules[2].decision, PassageDecision::Block);
    assert!(
        compile_ini("default", "")
            .unwrap()
            .rules
            .pathfinding
            .passage_rules
            .is_empty()
    );
}

#[test]
fn malformed_rules_are_rejected_at_the_authored_line() {
    for rule in [
        "Rule(Missing,Any,Any,Any,Block)",
        "Rule(Any,Any,Neutral,Any,Block)",
        "Rule(Any,Any,Any,Invisible,Block)",
        "Rule(Any,Any,Any,Any,Cost(-1))",
        "Rule(Any,Any,Any,Any,Cost(4294967296))",
        "Rule(Any,Any,Any,Any,Prospective())",
        "Rule(Any,Any,Any,Any,Block())",
        "Rule(Any,Any,Any,Block)",
        "Bad(Any,Any,Any,Any,Block)",
    ] {
        let text = format!("[Pathfinding]\nPassageRules={rule}\n");
        let errors = compile_ini("bad.ini", &text).unwrap_err();
        assert!(
            errors.iter().any(|e| e.line == 2 && e.source == "bad.ini"),
            "{rule}: {errors:?}"
        );
    }
}
