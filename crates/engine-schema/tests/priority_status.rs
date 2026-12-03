// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{ActorSelector, AreaSort, ConditionOp, RuleKind, StatusId, compile_ini};

#[test]
fn authored_priorities_and_status_compile_and_encode() {
    let ini = "[Tag:Valuable]\n[Entity:Vehicle]\n[Status:Marked]\nDuration=5\n\
[Condition:Marked]\nOp=Cond_HasStatus(Self,Marked)\n\
[SearchArea:Targets]\nRadius=5\nSortMode=HighestPriority\nPriorityTemplates=Vehicle(10)\nPriorityTags=Valuable(-2)\n";
    let compiled = compile_ini("priority.ini", ini).unwrap();
    assert_eq!(
        compiled.rules.conditions[0].op,
        Some(ConditionOp::HasStatus(ActorSelector::Self_, StatusId(0)))
    );
    assert_eq!(
        compiled.rules.search_areas[0].sort_mode,
        AreaSort::HighestPriority
    );
    assert_eq!(compiled.rules.area_priorities[0].templates.len(), 1);
    assert_eq!(compiled.rules.area_priorities[0].tags.len(), 1);
    assert!(compiled.symbols.iter().any(|s| s.kind == RuleKind::Status));
    assert_ne!(
        compiled.rules.to_bytes(),
        compile_ini("priority.ini", &ini.replace("Vehicle(10)", "Vehicle(11)"))
            .unwrap()
            .rules
            .to_bytes()
    );
}

#[test]
fn priorities_reject_invalid_references_duplicates_and_unused_configuration() {
    for field in [
        "PriorityTemplates=Missing(1)",
        "PriorityTags=Valuable(1),Valuable(2)",
        "PriorityTags=Valuable(foo)",
    ] {
        let ini = format!(
            "[Tag:Valuable]\n[SearchArea:A]\nRadius=1\nSortMode=HighestPriority\n{field}\n"
        );
        assert!(compile_ini("bad.ini", &ini).is_err(), "{field}");
    }
    assert!(
        compile_ini(
            "bad.ini",
            "[Tag:T]\n[SearchArea:A]\nRadius=1\nPriorityTags=T(1)\n"
        )
        .is_err()
    );
    assert!(
        compile_ini(
            "bad.ini",
            "[Condition:C]\nOp=Cond_HasStatus(Self,Missing)\n"
        )
        .is_err()
    );
}
