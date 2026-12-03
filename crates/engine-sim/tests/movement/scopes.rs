// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{map, sim, spawn};
use engine_schema::compile_ini;
use engine_sim::{AllianceId, Command, HouseId, HouseSetup, ScopeTarget, SideId, Sim};

#[test]
fn scopes_follow_commit_and_keep_old_alliance_state() {
    let ini = "[Tag:T]\n[Counter:A]\nScope=Ally\nMin=0\nMax=9\nInitial=0\n[Counter:G]\nScope=Global\nMin=0\nMax=9\nInitial=0\n[Entity:E]\nEvents=E\n[Event:E]\nEvent=OnSpawn\nEffect=Eff_AddCounter(OwnerAlliance,A,1),Eff_AddCounter(Global,G,1),Eff_SetTag(OwnerSide,T,true),Eff_SetTag(OwnerAlliance,T,true),Eff_SetTag(Global,T,true)\n";
    let compiled = compile_ini("scopes.ini", ini).unwrap();
    let a = compiled.symbols.counter("A").unwrap();
    let g = compiled.symbols.counter("G").unwrap();
    let tag = compiled.symbols.tag("T").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 1,
            alliance: 2,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    assert_eq!(sim.counter(ScopeTarget::Ally(AllianceId(2)), a), Some(1));
    assert!(sim.has_tag(ScopeTarget::Side(SideId(1)), tag));
    sim.step(&[
        Command::SetAlliance {
            house: HouseId(0),
            alliance: 3,
        },
        spawn(1, 0, 0),
    ])
    .unwrap();
    assert_eq!(sim.counter(ScopeTarget::Ally(AllianceId(2)), a), Some(1));
    assert_eq!(sim.counter(ScopeTarget::Ally(AllianceId(3)), a), Some(1));
    assert_eq!(sim.counter(ScopeTarget::Global, g), Some(2));
    assert!(sim.has_tag(ScopeTarget::Ally(AllianceId(2)), tag));
    assert!(sim.has_tag(ScopeTarget::Global, tag));
}

#[test]
fn empty_alliance_churn_does_not_accumulate_state() {
    let mut a = sim();
    let mut b = sim();
    a.step(&[
        Command::SetAlliance {
            house: HouseId(0),
            alliance: 99,
        },
        Command::SetAlliance {
            house: HouseId(0),
            alliance: 2,
        },
    ])
    .unwrap();
    b.step(&[]).unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn direct_group_counter_events_do_not_invent_a_house() {
    let text = "[Tag:T]\n[Counter:A]\nScope=Ally\nMin=0\nMax=9\nInitial=0\n[Counter:G]\nScope=Global\nMin=0\nMax=9\nInitial=0\n[Event:GlobalChange]\nEvent=OnCounterChanged(G)\nGlobal=yes\nEffect=Eff_SetTag(OwnerHouse,T,true),Eff_SetTag(OwnerSide,T,true),Eff_SetTag(OwnerAlliance,T,true),Eff_SetTag(Global,T,true)\n[Event:AllyChange]\nEvent=OnCounterChanged(A)\nGlobal=yes\nEffect=Eff_SetTag(OwnerHouse,T,true),Eff_SetTag(OwnerAlliance,T,true)\n";
    let compiled = compile_ini("groups.ini", text).unwrap();
    let a = compiled.symbols.counter("A").unwrap();
    let g = compiled.symbols.counter("G").unwrap();
    let tag = compiled.symbols.tag("T").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 1,
            alliance: 2,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::AddCounter {
            target: ScopeTarget::Global,
            counter: g,
            delta: 1,
        },
        Command::AddCounter {
            target: ScopeTarget::Ally(AllianceId(99)),
            counter: a,
            delta: 1,
        },
    ])
    .unwrap();
    assert!(sim.has_tag(ScopeTarget::Global, tag));
    assert!(sim.has_tag(ScopeTarget::Ally(AllianceId(99)), tag));
    assert!(!sim.has_tag(ScopeTarget::House(HouseId(0)), tag));
    assert!(!sim.has_tag(ScopeTarget::Side(SideId(1)), tag));
    assert!(!sim.has_tag(ScopeTarget::Ally(AllianceId(2)), tag));
}

#[test]
fn unused_alliance_is_pruned_after_counter_and_tag_reset() {
    let text = "[Tag:T]\n[Counter:A]\nScope=Ally\nMin=0\nMax=9\nInitial=0\n[Event:Change]\nEvent=OnCounterChanged(A)\nGlobal=yes\nEffect=Eff_SetTag(OwnerAlliance,T,true),Eff_SetTag(OwnerAlliance,T,false)\n";
    let compiled = compile_ini("groups.ini", text).unwrap();
    let counter = compiled.symbols.counter("A").unwrap();
    let setup = vec![HouseSetup {
        side: 1,
        alliance: 2,
    }];
    let mut a = Sim::try_new_on_map(compiled.rules.clone(), setup.clone(), map()).unwrap();
    let mut b = Sim::try_new_on_map(compiled.rules, setup, map()).unwrap();
    let target = ScopeTarget::Ally(AllianceId(99));
    a.step(&[
        Command::AddCounter {
            target,
            counter,
            delta: 1,
        },
        Command::AddCounter {
            target,
            counter,
            delta: -1,
        },
    ])
    .unwrap();
    b.step(&[]).unwrap();
    assert_eq!(a.counter(target, counter), Some(0));
    assert_eq!(a.state_hash(), b.state_hash());
}
