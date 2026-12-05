// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::compile_ini;
use engine_sim::{Command, DiagnosticKind, HouseId, HouseOutcome, ScopeTarget, Sim};

const INI: &str = "\
[Counter:Lose]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Counter:Win]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Counter:Notices]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Event:RequestLoss]\nGlobal=yes\nEvent=OnCounterChanged(Lose)\nEffect=Eff_DefeatHouse(OwnerHouse),Eff_DefeatHouse(OwnerHouse)\n\
[Event:RequestWin]\nGlobal=yes\nEvent=OnCounterChanged(Win)\nEffect=Eff_VictoryHouse(OwnerHouse)\n\
[Event:AfterLoss]\nGlobal=yes\nEvent=OnHouseDefeated\nEffect=Eff_AddCounter(OwnerHouse,Notices,1)\n";

#[test]
fn outcomes_are_house_scoped_terminal_and_defeat_is_emitted_once() {
    let compiled = compile_ini("house-outcome.ini", INI).unwrap();
    let lose = compiled.symbols.counter("Lose").unwrap();
    let win = compiled.symbols.counter("Win").unwrap();
    let notices = compiled.symbols.counter("Notices").unwrap();
    let mut sim = Sim::new(compiled.rules, 2);
    let counter = |house, id| sim.counter(ScopeTarget::House(HouseId(house)), id);
    assert_eq!(counter(0, notices), Some(0));
    let command = |house, counter| Command::AddCounter {
        target: ScopeTarget::House(HouseId(house)),
        counter,
        delta: 1,
    };
    sim.step(&[command(0, lose)]).unwrap();
    assert_eq!(sim.house_outcome(HouseId(0)), Some(HouseOutcome::Defeated));
    assert_eq!(sim.house_outcome(HouseId(1)), Some(HouseOutcome::Active));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), notices),
        Some(1)
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(1)), notices),
        Some(0)
    );
    sim.step(&[command(0, lose), command(0, win), command(1, win)])
        .unwrap();
    assert_eq!(sim.house_outcome(HouseId(0)), Some(HouseOutcome::Defeated));
    assert_eq!(
        sim.house_outcome(HouseId(1)),
        Some(HouseOutcome::Victorious)
    );
    assert_eq!(sim.house_outcome(HouseId(2)), None);
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), notices),
        Some(1)
    );
}

#[test]
fn conflicting_outcomes_discard_the_whole_bucket_independent_of_rule_names() {
    for (first, second) in [("A", "Z"), ("Z", "A")] {
        let ini = format!(
            "\
[Counter:Trigger]\nScope=House\nMin=0\nMax=1\nInitial=0\n\
[Counter:Committed]\nScope=House\nMin=0\nMax=1\nInitial=0\n\
[Event:{first}]\nGlobal=yes\nEvent=OnCounterChanged(Trigger)\nEffect=Eff_DefeatHouse(OwnerHouse),Eff_AddCounter(OwnerHouse,Committed,1)\n\
[Event:{second}]\nGlobal=yes\nEvent=OnCounterChanged(Trigger)\nEffect=Eff_VictoryHouse(OwnerHouse)\n"
        );
        let compiled = compile_ini("house-conflict.ini", &ini).unwrap();
        let trigger = compiled.symbols.counter("Trigger").unwrap();
        let committed = compiled.symbols.counter("Committed").unwrap();
        let mut sim = Sim::new(compiled.rules, 1);
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: trigger,
            delta: 1,
        }])
        .unwrap();
        assert_eq!(sim.house_outcome(HouseId(0)), Some(HouseOutcome::Active));
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), committed),
            Some(0)
        );
        assert!(
            sim.diagnostics()
                .iter()
                .any(|d| d.kind == DiagnosticKind::ConflictingHouseOutcomeWrites)
        );
    }
}
