// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::{EventId, RuleKind, compile_ini};
use engine_sim::{Command, HouseId, Position, RuntimeUnsupported, ScopeTarget, Sim};

fn expression(depth: u8) -> String {
    if depth == 0 {
        "1".to_string()
    } else {
        let child = expression(depth - 1);
        format!("Add({child},{child})")
    }
}

fn ini(count: usize, extra_leaf: bool) -> String {
    let mut leaves = vec!["Leaf"; count];
    if extra_leaf {
        leaves.push("Always");
    }
    format!(
        "[Tag:Passed]\n[Entity:Unit]\nEvents=Check\n\
         [Event:Check]\nEvent=OnSpawn\nCondition=Root\nEffect=Eff_SetTag(Self,Passed,true)\n\
         [Condition:Root]\nAll={}\n\
         [Condition:Leaf]\nOp=Cond_ValueGTE(Long,Zero)\n\
         [Condition:Always]\nOp=Cond_Always\n\
         [ValueExpr:Long]\nExpr={}\n[ValueExpr:Zero]\nExpr=0\n",
        leaves.join(","),
        expression(5)
    )
}

#[test]
fn combined_graph_and_value_work_is_checked_at_the_runtime_limit() {
    // A 63-op value plus a 1-op value costs 64; each referenced leaf costs
    // two graph visits, the root costs two, and an Always leaf costs two.
    // 62 * 66 + 2 + 2 = 4096, exactly the evaluation budget.
    let compiled = compile_ini("condition-at-limit.ini", &ini(62, true)).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let tag = compiled.symbols.tag("Passed").unwrap();
    let mut sim = Sim::try_new(compiled.rules, 1).unwrap();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_int(0),
            y: SimFixed::from_int(0),
        },
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(entity), tag));

    // One more repeated expression exceeds the shared per-condition budget.
    let compiled = compile_ini("condition-over-limit.ini", &ini(63, false)).unwrap();
    let event = compiled
        .symbols
        .iter()
        .find(|symbol| symbol.kind == RuleKind::Event && symbol.name == "Check")
        .unwrap()
        .id;
    let error = Sim::try_new(compiled.rules, 1).err().unwrap();
    assert!(
        error
            .unsupported_operations
            .contains(&RuntimeUnsupported::Event(EventId(event)))
    );
}
