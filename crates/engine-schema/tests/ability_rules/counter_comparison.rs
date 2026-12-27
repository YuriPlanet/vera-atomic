// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::compile_ini;

#[test]
fn counters_are_value_inputs_only() {
    let check = |expr: &str| {
        let text = format!(
            "[Counter:N]\nScope=Entity\nMin=-1\nMax=2\nInitial=0\n[Condition:C]\nOp={expr}\n"
        );
        compile_ini("comparison.ini", &text)
    };
    for op in ["GT", "GTE", "LT"] {
        check(&format!(
            "Cond_Value{op}(Counter(Self,N),Counter(Target,N))"
        ))
        .unwrap();
        for bad in [
            format!("Cond_Counter{op}(Self,N,0)"),
            format!("Cond_Value{op}(Counter(Self,Missing),1)"),
            format!("Cond_Value{op}(Counter(Unknown,N),1)"),
            format!("Cond_Value{op}(Counter(Self,N),)"),
        ] {
            assert!(check(&bad).is_err(), "{bad}");
        }
    }
}
