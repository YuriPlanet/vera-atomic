// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{Command, ScopeTarget};

#[test]
fn missed_observation_invalidates_an_unproved_hold_instead_of_firing() {
    let compiled = engine_schema::compile_ini(
        "bounded.ini",
        r#"
[Counter:Input]
Scope=Global
Min=0
Max=5
Initial=0
[Counter:Confirmed]
Scope=Global
Min=0
Max=5
Initial=0
[Event:Proof]
Global=yes
Event=OnWatch
Watch.Scope=Global
Watch.Hold=3
Condition=Cond_ValueGTE(Counter(Global,Input),1)
Effect=Eff_AddCounter(Global,Confirmed,1)
"#,
    )
    .unwrap();
    let mut sim = Sim::try_new(compiled.rules, 1).unwrap();
    let input = |delta| Command::AddCounter {
        target: ScopeTarget::Global,
        counter: compiled.symbols.counter("Input").unwrap(),
        delta,
    };
    sim.step(&[input(1)]).unwrap();
    assert_eq!(sim.watch_stats().deadlines, 1);
    sim.watches.as_mut().unwrap().work = 0;
    sim.step(&[input(-1)]).unwrap();
    assert!(matches!(
        sim.diagnostics(),
        [Diagnostic {
            kind: DiagnosticKind::WatchWorkLimit,
            ..
        }]
    ));
    assert_eq!(sim.watch_stats().deadlines, 0);
    sim.step(&[input(1)]).unwrap();
    sim.step(&[]).unwrap();
    let result = compiled.symbols.counter("Confirmed").unwrap();
    assert_eq!(sim.counter(ScopeTarget::Global, result), Some(0));
    sim.step(&[input(-1)]).unwrap();
    sim.step(&[input(1)]).unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Global, result), Some(1));
}
