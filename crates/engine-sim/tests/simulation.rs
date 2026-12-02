// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::{CounterId, EventId, IniLayer, TemplateId, compile_ini, compile_layers};
use engine_sim::{
    Command, Diagnostic, DiagnosticKind, EntityId, HouseId, Position, RuntimeUnsupported,
    ScopeTarget, Sim, StepError,
};

fn sim(ini: &str, houses: u32) -> Sim {
    Sim::new(
        compile_ini("test.ini", ini).expect("valid rules").rules,
        houses,
    )
}
fn pos() -> Position {
    Position {
        x: SimFixed::from_int(2),
        y: SimFixed::from_int(-3),
    }
}
fn spawn(house: u32) -> Command {
    Command::Spawn {
        template: TemplateId(0),
        house: HouseId(house),
        position: pos(),
    }
}

fn probe_ids(rules: &engine_sim::Rules) -> (EntityId, EntityId) {
    let mut probe = Sim::new(rules.clone(), 1);
    probe.step(&[spawn(0)]).unwrap();
    let first = probe.entities().next().unwrap();
    probe
        .step(&[Command::Despawn { entity: first }, spawn(0)])
        .unwrap();
    (first, probe.entities().next().unwrap())
}

const BASE: &str = "[Tag:Ready]\n[Counter:Count]\nScope=Entity\nMin=0\nMax=10\nInitial=1\n[Entity:Drone]\nTags=Ready\n";

#[test]
fn reuse_clears_components_and_old_handles() {
    let compiled = compile_ini("test.ini", &format!("{BASE}[Entity:Empty]\nTags=\n")).unwrap();
    let empty = compiled.symbols.template("Empty").unwrap();
    let ready = compiled.symbols.tag("Ready").unwrap();
    let mut s = Sim::new(compiled.rules, 1);
    assert_eq!(s.step(&[spawn(0), spawn(0), spawn(0)]), Ok(1));
    let handles: Vec<_> = s.entities().collect();
    s.step(&[
        Command::AddCounter {
            target: ScopeTarget::Entity(handles[1]),
            counter: CounterId(0),
            delta: 5,
        },
        Command::Despawn { entity: handles[1] },
        Command::Spawn {
            template: empty,
            house: HouseId(0),
            position: pos(),
        },
    ])
    .unwrap();
    let replacement = s.entities().nth(1).unwrap();
    assert_ne!(replacement, handles[1]);
    assert!(!s.is_alive(handles[1]));
    assert_eq!(s.position(handles[1]), None);
    assert_eq!(s.position(replacement), Some(pos()));
    assert_eq!(
        s.counter(ScopeTarget::Entity(replacement), CounterId(0)),
        Some(1)
    );
    assert!(s.has_tag(ScopeTarget::Entity(handles[2]), ready));
    assert!(!s.has_tag(ScopeTarget::Entity(replacement), ready));
}

#[test]
fn hash_ignores_sparse_swap_order_and_tracks_frame() {
    let mut a = sim(BASE, 1);
    let mut b = sim(BASE, 1);
    a.step(&[spawn(0), spawn(0), spawn(0)]).unwrap();
    b.step(&[spawn(0), spawn(0), spawn(0)]).unwrap();
    let h = a.entities().collect::<Vec<_>>();
    // A ends with dense order [2, 1] after swap-removal; B has [1, 2].
    let add = |entity, delta| Command::AddCounter {
        target: ScopeTarget::Entity(entity),
        counter: CounterId(0),
        delta,
    };
    a.step(&[
        add(h[0], 5),
        add(h[1], 5),
        add(h[2], 5),
        Command::Despawn { entity: h[0] },
        spawn(0),
    ])
    .unwrap();
    b.step(&[
        add(h[1], 5),
        add(h[2], 5),
        Command::Despawn { entity: h[0] },
        spawn(0),
    ])
    .unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
    b.step(&[]).unwrap();
    assert_ne!(a.state_hash(), b.state_hash());
}

#[test]
fn ini_spawn_threshold_sets_entity_tag_in_one_command() {
    let ini = "[Tag:Ready]\n[Counter:Count]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n[Entity:Drone]\nTags=\nEvents=Start,Threshold\n[Event:Start]\nEvent=OnSpawn\nCondition=\nEffect=Eff_AddCounter(Self,Count,2)\n[Event:Threshold]\nEvent=OnCounterChanged(Count)\nCondition=Cond_CounterGTE(Self,Count,2)\nEffect=Eff_SetTag(Self,Ready,true)\n";
    let compiled = compile_ini("test.ini", ini).unwrap();
    let template = compiled.symbols.template("Drone").unwrap();
    let counter = compiled.symbols.counter("Count").unwrap();
    let tag = compiled.symbols.tag("Ready").unwrap();
    let mut s = Sim::new(compiled.rules, 1);
    s.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: pos(),
    }])
    .unwrap();
    let entity = s.entities().next().unwrap();
    assert_eq!(s.counter(ScopeTarget::Entity(entity), counter), Some(2));
    assert!(s.has_tag(ScopeTarget::Entity(entity), tag));
}

#[test]
fn derived_events_are_fifo_and_follow_the_modified_house() {
    let ini = "[Tag:Mark]\n[Tag:Seen]\n[Counter:A]\nScope=House\nMin=0\nMax=10\nInitial=0\n[Counter:B]\nScope=House\nMin=0\nMax=10\nInitial=0\n[Counter:C]\nScope=House\nMin=0\nMax=10\nInitial=0\n[Entity:Drone]\nEvents=Start\n[Event:Start]\nEvent=OnSpawn\nEffect=Eff_AddCounter(OwnerHouse,A,1),Eff_AddCounter(OwnerHouse,B,1)\n[Event:First]\nGlobal=yes\nEvent=OnCounterChanged(A)\nEffect=Eff_AddCounter(OwnerHouse,C,1)\n[Event:Second]\nGlobal=yes\nEvent=OnCounterChanged(B)\nCondition=Cond_HasTag(OwnerHouse,Mark)\nEffect=Eff_SetTag(OwnerHouse,Seen,true)\n[Event:Third]\nGlobal=yes\nEvent=OnCounterChanged(C)\nEffect=Eff_SetTag(OwnerHouse,Mark,true)\n";
    let compiled = compile_ini("test.ini", ini).unwrap();
    let mark = compiled.symbols.tag("Mark").unwrap();
    let seen = compiled.symbols.tag("Seen").unwrap();
    let mut s = Sim::new(compiled.rules, 2);
    s.step(&[spawn(0)]).unwrap();
    assert!(s.has_tag(ScopeTarget::House(HouseId(0)), mark));
    assert!(!s.has_tag(ScopeTarget::House(HouseId(1)), mark));
    // B is processed before the C event it follows in the queue.
    assert!(!s.has_tag(ScopeTarget::House(HouseId(0)), seen));
    assert!(!s.has_tag(ScopeTarget::House(HouseId(1)), seen));
}

#[test]
fn clamped_changes_to_house_counter_emit_only_once() {
    let ini = "[Counter:Count]\nScope=House\nMin=0\nMax=1\nInitial=0\n[Counter:Emitted]\nScope=House\nMin=0\nMax=10\nInitial=0\n[Entity:Drone]\nEvents=Start\n[Event:Start]\nEvent=OnSpawn\nEffect=Eff_AddCounter(OwnerHouse,Count,1)\n[Event:Change]\nGlobal=yes\nEvent=OnCounterChanged(Count)\nEffect=Eff_AddCounter(OwnerHouse,Emitted,1)\n";
    let compiled = compile_ini("test.ini", ini).unwrap();
    let emitted = compiled.symbols.counter("Emitted").unwrap();
    let mut s = Sim::new(compiled.rules, 1);
    s.step(&[spawn(0), spawn(0)]).unwrap();
    assert_eq!(s.counter(ScopeTarget::House(HouseId(0)), emitted), Some(1));
}

#[test]
fn ini_spawn_threshold_sets_house_tag_in_one_command_and_isolates_houses() {
    let ini = "[Tag:Ready]\n[Counter:Count]\nScope=House\nMin=0\nMax=10\nInitial=0\n[Entity:Drone]\nEvents=Start\n[Event:Start]\nEvent=OnSpawn\nEffect=Eff_AddCounter(OwnerHouse,Count,2)\n[Event:Threshold]\nGlobal=yes\nEvent=OnCounterChanged(Count)\nCondition=Cond_CounterGTE(OwnerHouse,Count,2)\nEffect=Eff_SetTag(OwnerHouse,Ready,true)\n";
    let compiled = compile_ini("test.ini", ini).unwrap();
    let template = compiled.symbols.template("Drone").unwrap();
    let counter = compiled.symbols.counter("Count").unwrap();
    let tag = compiled.symbols.tag("Ready").unwrap();
    let mut s = Sim::new(compiled.rules, 2);
    s.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: pos(),
    }])
    .unwrap();
    assert_eq!(s.counter(ScopeTarget::House(HouseId(0)), counter), Some(2));
    assert!(s.has_tag(ScopeTarget::House(HouseId(0)), tag));
    assert_eq!(s.counter(ScopeTarget::House(HouseId(1)), counter), Some(0));
    assert!(!s.has_tag(ScopeTarget::House(HouseId(1)), tag));
}

#[test]
fn hash_includes_free_list_order() {
    let mut a = sim(BASE, 1);
    let mut b = sim(BASE, 1);
    a.step(&[spawn(0), spawn(0)]).unwrap();
    b.step(&[spawn(0), spawn(0)]).unwrap();
    let h: Vec<_> = a.entities().collect();
    a.step(&[
        Command::Despawn { entity: h[0] },
        Command::Despawn { entity: h[1] },
    ])
    .unwrap();
    b.step(&[
        Command::Despawn { entity: h[1] },
        Command::Despawn { entity: h[0] },
    ])
    .unwrap();
    assert_ne!(a.state_hash(), b.state_hash());
    a.step(&[spawn(0)]).unwrap();
    b.step(&[spawn(0)]).unwrap();
    assert_ne!(a.entities().next().unwrap(), b.entities().next().unwrap());
}

#[test]
fn house_only_events_do_not_satisfy_negative_entity_conditions() {
    let ini = "[Tag:Ready]\n[Counter:Count]\nScope=House\nMin=0\nMax=10\nInitial=0\n[Entity:Drone]\nTags=\nEvents=Wrong\n[Event:Wrong]\nGlobal=yes\nEvent=OnCounterChanged(Count)\nCondition=Cond_HasTag(Self,Ready,false)\nEffect=Eff_SetTag(OwnerHouse,Ready,true)\n";
    let compiled = compile_ini("test.ini", ini).unwrap();
    let ready = compiled.symbols.tag("Ready").unwrap();
    let mut s = Sim::new(compiled.rules, 2);
    s.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: CounterId(0),
        delta: 1,
    }])
    .unwrap();
    assert!(!s.has_tag(ScopeTarget::House(HouseId(0)), ready));
    assert_eq!(
        s.counter(ScopeTarget::House(HouseId(0)), CounterId(0)),
        Some(1)
    );
    assert_eq!(
        s.counter(ScopeTarget::House(HouseId(1)), CounterId(0)),
        Some(0)
    );
}

#[test]
fn clamp_no_change_and_invalid_command_are_fail_stop() {
    let mut s = sim(BASE, 1);
    s.step(&[spawn(0)]).unwrap();
    let e = s.entities().next().unwrap();
    s.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(e),
        counter: CounterId(0),
        delta: i64::MAX,
    }])
    .unwrap();
    assert_eq!(s.counter(ScopeTarget::Entity(e), CounterId(0)), Some(10));
    let result = s.step(&[
        Command::AddCounter {
            target: ScopeTarget::Entity(e),
            counter: CounterId(0),
            delta: i64::MIN,
        },
        Command::Despawn {
            entity: EntityId::from_wire(42).unwrap(),
        },
    ]);
    assert!(matches!(result, Err(StepError::InvalidEntity(_))));
    assert_eq!(s.counter(ScopeTarget::Entity(e), CounterId(0)), Some(0));
    assert_eq!(s.step(&[]), Err(StepError::Halted));
}

#[test]
fn depth_limit_drops_only_the_active_chain() {
    let ini = "[Counter:Count]\nScope=Entity\nMin=0\nMax=100\nInitial=0\n[Entity:Drone]\nTags=\nEvents=Loop\n[Event:Loop]\nEvent=OnCounterChanged(Count)\nCondition=\nEffect=Eff_AddCounter(Self,Count,1)\n";
    let mut s = sim(ini, 1);
    s.step(&[spawn(0)]).unwrap();
    let e = s.entities().next().unwrap();
    assert_eq!(
        s.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(e),
            counter: CounterId(0),
            delta: 1
        }]),
        Ok(2)
    );
    assert_eq!(
        s.diagnostics(),
        &[Diagnostic {
            frame: 2,
            rule: EventId(0),
            kind: DiagnosticKind::DepthLimit
        }]
    );
    assert_eq!(s.counter(ScopeTarget::Entity(e), CounterId(0)), Some(17));
    assert_eq!(s.step(&[]), Ok(3));
    assert!(s.diagnostics().is_empty());
}

#[test]
fn breadth_limit_reports_producing_rule() {
    let counters = (0..257)
        .map(|i| format!("[Counter:C{i:03}]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n"))
        .collect::<String>();
    let effects = (0..257)
        .map(|i| format!("Eff_AddCounter(Self,C{i:03},1)"))
        .collect::<Vec<_>>()
        .join(",");
    let ini = format!(
        "{counters}[Tag:Partial]\n[Entity:Drone]\nEvents=Many\n[Event:Many]\nEvent=OnSpawn\nEffect=Eff_SetTag(Self,Partial,true),{effects}\n"
    );
    let compiled = compile_ini("test.ini", &ini).unwrap();
    let partial = compiled.symbols.tag("Partial").unwrap();
    let mut s = Sim::new(compiled.rules, 1);
    assert_eq!(s.step(&[spawn(0), spawn(0)]), Ok(1));
    assert_eq!(
        s.diagnostics(),
        &[Diagnostic {
            frame: 1,
            rule: EventId(0),
            kind: DiagnosticKind::EventLimit
        }; 2]
    );
    for entity in s.entities() {
        assert!(!s.has_tag(ScopeTarget::Entity(entity), partial));
        assert_eq!(
            s.counter(ScopeTarget::Entity(entity), CounterId(0)),
            Some(0)
        );
        assert_eq!(
            s.counter(ScopeTarget::Entity(entity), CounterId(256)),
            Some(0)
        );
    }
    assert_eq!(s.step(&[]), Ok(2));
    assert!(s.diagnostics().is_empty());
}

#[test]
fn renamed_rules_share_snapshot_and_merge_conflicting_writes() {
    fn run(first: &str, second: &str) -> (Vec<(bool, bool)>, i64) {
        let ini = format!(
            "[Tag:Gate]\n[Tag:Result]\n[Tag:Seen]\n[Counter:C]\nScope=House\nMin=0\nMax=10\nInitial=9\n[Entity:Drone]\nEvents={first},{second}\n[Event:{first}]\nEvent=OnSpawn\nCondition=Cond_HasTag(OwnerHouse,Gate,false)\nEffect=Eff_SetTag(OwnerHouse,Gate,true),Eff_SetTag(Self,Result,true),Eff_SetTag(Self,Seen,true),Eff_AddCounter(OwnerHouse,C,5)\n[Event:{second}]\nEvent=OnSpawn\nCondition=Cond_HasTag(OwnerHouse,Gate,false)\nEffect=Eff_SetTag(Self,Result,false),Eff_AddCounter(OwnerHouse,C,-3)\n"
        );
        let compiled = compile_ini("test.ini", &ini).unwrap();
        let seen = compiled.symbols.tag("Seen").unwrap();
        let result = compiled.symbols.tag("Result").unwrap();
        let c = compiled.symbols.counter("C").unwrap();
        let mut s = Sim::new(compiled.rules, 1);
        s.step(&[spawn(0), spawn(0)]).unwrap();
        let state = s
            .entities()
            .map(|e| {
                (
                    s.has_tag(ScopeTarget::Entity(e), result),
                    s.has_tag(ScopeTarget::Entity(e), seen),
                )
            })
            .collect();
        (state, s.counter(ScopeTarget::House(HouseId(0)), c).unwrap())
    }
    let expected = (vec![(false, true), (false, false)], 10);
    assert_eq!(run("A", "Z"), expected);
    assert_eq!(run("Z", "A"), expected);
}

#[test]
fn frame_budget_fuses_remaining_roots_and_resets_next_frame() {
    use engine_sim::MAX_FRAME_DERIVED_EVENTS;
    let ini = "[Counter:C]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n[Entity:Drone]\nEvents=Start\n[Event:Start]\nEvent=OnSpawn\nEffect=Eff_AddCounter(Self,C,1)\n";
    let mut s = sim(ini, 1);
    s.step(&vec![spawn(0); MAX_FRAME_DERIVED_EVENTS + 2])
        .unwrap();
    assert_eq!(
        s.diagnostics(),
        &[Diagnostic {
            frame: 1,
            rule: EventId(0),
            kind: DiagnosticKind::FrameEventLimit
        }]
    );
    let entities: Vec<_> = s.entities().collect();
    assert_eq!(
        s.counter(
            ScopeTarget::Entity(entities[MAX_FRAME_DERIVED_EVENTS - 1]),
            CounterId(0)
        ),
        Some(1)
    );
    assert_eq!(
        s.counter(
            ScopeTarget::Entity(entities[MAX_FRAME_DERIVED_EVENTS]),
            CounterId(0)
        ),
        Some(0)
    );
    s.step(&[spawn(0)]).unwrap();
    assert!(s.diagnostics().is_empty());
    assert_eq!(
        s.counter(
            ScopeTarget::Entity(s.entities().last().unwrap()),
            CounterId(0)
        ),
        Some(1)
    );
}

#[test]
fn commands_complete_before_root_events_and_stale_roots_are_dropped() {
    let ini = "[Tag:Ready]\n[Counter:Count]\nScope=House\nMin=0\nMax=10\nInitial=0\n[Entity:Drone]\nTags=\nEvents=Start\n[Event:Start]\nEvent=OnSpawn\nCondition=Cond_CounterGTE(OwnerHouse,Count,1)\nEffect=Eff_SetTag(Self,Ready,true)\n";
    let compiled = compile_ini("test.ini", ini).unwrap();
    let ready = compiled.symbols.tag("Ready").unwrap();
    let (_, next) = probe_ids(&compiled.rules);
    let mut s = Sim::new(compiled.rules, 1);
    s.step(&[
        spawn(0),
        Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: CounterId(0),
            delta: 1,
        },
    ])
    .unwrap();
    let old = s.entities().next().unwrap();
    assert!(s.has_tag(ScopeTarget::Entity(old), ready));
    s.step(&[
        Command::Despawn { entity: old },
        spawn(0),
        Command::Despawn { entity: next },
        spawn(0),
    ])
    .unwrap();
    let replacement = s.entities().next().unwrap();
    assert_ne!(replacement, old);
    assert!(s.has_tag(ScopeTarget::Entity(replacement), ready));
}

#[test]
fn stale_spawn_cannot_mutate_replacement_or_house() {
    let ini = "[Tag:Ready]\n[Entity:Drone]\nTags=\nEvents=Start\n[Entity:Empty]\nTags=\nEvents=Start\n[Event:Start]\nEvent=OnSpawn\nCondition=\nEffect=Eff_SetTag(OwnerHouse,Ready,true)\n";
    let compiled = compile_ini("test.ini", ini).unwrap();
    let ready = compiled.symbols.tag("Ready").unwrap();
    let (first, next) = probe_ids(&compiled.rules);
    let mut s = Sim::new(compiled.rules, 1);
    // Both spawn roots become stale, leaving the house untouched.
    s.step(&[
        spawn(0),
        Command::Despawn { entity: first },
        Command::Spawn {
            template: TemplateId(1),
            house: HouseId(0),
            position: pos(),
        },
        Command::Despawn { entity: next },
    ])
    .unwrap();
    assert!(!s.has_tag(ScopeTarget::House(HouseId(0)), ready));
}

#[test]
fn independent_roots_continue_after_limit() {
    let ini = "[Counter:Count]\nScope=Entity\nMin=0\nMax=100\nInitial=0\n[Entity:Drone]\nTags=\nEvents=Loop\n[Event:Loop]\nEvent=OnCounterChanged(Count)\nCondition=\nEffect=Eff_AddCounter(Self,Count,1)\n";
    let mut s = sim(ini, 1);
    s.step(&[spawn(0), spawn(0)]).unwrap();
    let e: Vec<_> = s.entities().collect();
    let add = |entity| Command::AddCounter {
        target: ScopeTarget::Entity(entity),
        counter: CounterId(0),
        delta: 1,
    };
    s.step(&[add(e[0]), add(e[1])]).unwrap();
    assert_eq!(s.diagnostics().len(), 2);
    for entity in e {
        assert_eq!(
            s.counter(ScopeTarget::Entity(entity), CounterId(0)),
            Some(17)
        );
    }
    assert_eq!(s.step(&[]), Ok(3));
}

#[test]
fn layered_compilation_runs_shared_template_event_and_rejects_unsupported() {
    let ini = "[Counter:C]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n[Entity:A]\nEvents=E\n[Entity:B]\n[Event:E]\nEvent=OnSpawn\nCondition=Cond_Always\nEffect=Eff_AddCounter(Self,C,1)\n";
    let compiled = compile_layers(&[IniLayer {
        name: "typed.ini",
        text: ini,
    }])
    .unwrap();
    let mut sim = Sim::try_new(compiled.rules, 1).unwrap();
    sim.step(&[
        spawn(0),
        Command::Spawn {
            template: TemplateId(1),
            house: HouseId(0),
            position: pos(),
        },
    ])
    .unwrap();
    let e: Vec<_> = sim.entities().collect();
    assert_eq!(
        sim.counter(ScopeTarget::Entity(e[0]), CounterId(0)),
        Some(1)
    );
    assert_eq!(
        sim.counter(ScopeTarget::Entity(e[1]), CounterId(0)),
        Some(0)
    );

    let unsupported = ini.replace("OnSpawn", "OnEntityEnterArea");
    let compiled = compile_layers(&[IniLayer {
        name: "typed.ini",
        text: &unsupported,
    }])
    .unwrap();
    let Err(error) = Sim::try_new(compiled.rules, 1) else {
        panic!("unsupported event accepted");
    };
    assert_eq!(
        error.unsupported_operations,
        [RuntimeUnsupported::Event(EventId(0))]
    );
}

#[test]
fn typed_owner_house_selectors_and_stale_reused_slots() {
    let ini = "[Tag:T]\n[Counter:H]\nScope=House\nMin=0\nMax=10\nInitial=0\n[Entity:A]\nTags=T\nEvents=E\n[Entity:B]\n[Event:E]\nEvent=OnSpawn\nCondition=Cond_HasTag(Self,T)\nEffect=Eff_AddCounter(OwnerHouse,H,1),Eff_SetTag(OwnerHouse,T,true)\n";
    let compiled = compile_layers(&[IniLayer {
        name: "typed.ini",
        text: ini,
    }])
    .unwrap();
    let tag = compiled.symbols.tag("T").unwrap();
    let (first, _) = probe_ids(&compiled.rules);
    let mut sim = Sim::try_new(compiled.rules, 1).unwrap();
    sim.step(&[
        spawn(0),
        Command::Despawn { entity: first },
        Command::Spawn {
            template: TemplateId(1),
            house: HouseId(0),
            position: pos(),
        },
    ])
    .unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), CounterId(0)),
        Some(0)
    );
    assert!(!sim.has_tag(ScopeTarget::House(HouseId(0)), tag));
    sim.step(&[spawn(0)]).unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), CounterId(0)),
        Some(1)
    );
    assert!(sim.has_tag(ScopeTarget::House(HouseId(0)), tag));
    let mismatch = ini.replace("OwnerHouse,H,1", "Self,H,1");
    let compiled = compile_layers(&[IniLayer {
        name: "typed.ini",
        text: &mismatch,
    }])
    .unwrap();
    let Err(error) = Sim::try_new(compiled.rules, 1) else {
        panic!("scope mismatch accepted");
    };
    assert_eq!(
        error.unsupported_operations,
        [RuntimeUnsupported::Event(EventId(0))]
    );
}

#[test]
fn global_counter_scope_is_supported() {
    let ini = "[Counter:C]\nScope=Global\nMin=0\nMax=10\nInitial=0\n[Entity:A]\n";
    let compiled = compile_layers(&[IniLayer {
        name: "typed.ini",
        text: ini,
    }])
    .unwrap();
    let sim = Sim::try_new(compiled.rules, 1).unwrap();
    assert_eq!(sim.counter(ScopeTarget::Global, CounterId(0)), Some(0));
}

#[test]
fn unsupported_entity_fields_are_reported_by_template_id() {
    let ini = "[Entity:A]\nAppearance.Alpha=50%\n";
    let compiled = compile_layers(&[IniLayer {
        name: "typed.ini",
        text: ini,
    }])
    .unwrap();
    let Err(error) = Sim::try_new(compiled.rules, 1) else {
        panic!("unsupported entity field accepted");
    };
    assert_eq!(
        error.unsupported_operations,
        [RuntimeUnsupported::Entity(TemplateId(0))]
    );
}

#[test]
fn capability_checks_selectors_and_counter_scope_only_for_mounted_events() {
    let base = "[Tag:T]\n[Counter:C]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n[Entity:Drone]\nEvents=E\n[Event:E]\nEvent=OnSpawn\nCondition=Cond_HasTag(Self,T)\nEffect=Eff_AddCounter(Self,C,1)\n";
    for (from, to) in [
        ("Cond_HasTag(Self,T)", "Cond_CounterGTE(OwnerHouse,C,0)"),
        ("Eff_AddCounter(Self,C,1)", "Eff_AddCounter(OwnerHouse,C,1)"),
    ] {
        let text = base.replace(from, to);
        let compiled = compile_ini("test.ini", &text).unwrap();
        assert_eq!(
            Sim::try_new(compiled.rules, 1)
                .err()
                .unwrap()
                .unsupported_operations,
            [RuntimeUnsupported::Event(EventId(0))],
            "{to}"
        );
        let unattached = text.replace("Events=E\n", "");
        let compiled = compile_ini("test.ini", &unattached).unwrap();
        assert!(Sim::try_new(compiled.rules, 1).is_ok(), "{to}");
    }
}

#[test]
fn comparisons_and_tag_removal_follow_explicit_actors() {
    let ini = "[Tag:T]\n[Tag:Result]\n[Counter:E]\nScope=Entity\nMin=0\nMax=10\nInitial=2\n[Counter:H]\nScope=House\nMin=0\nMax=10\nInitial=3\n[Entity:Drone]\nTags=T\nEvents=E\n[Event:E]\nEvent=OnSpawn\nCondition=Cond_CounterGT(OwnerHouse,H,2),Cond_CounterLT(Self,E,3),Cond_CounterGTE(Self,E,2)\nEffect=Eff_SetTag(Self,T,false),Eff_SetTag(OwnerHouse,Result,true),Eff_AddCounter(Self,E,1),Eff_AddCounter(OwnerHouse,H,1)\n";
    let compiled = compile_ini("test.ini", ini).unwrap();
    let tag = compiled.symbols.tag("T").unwrap();
    let result = compiled.symbols.tag("Result").unwrap();
    let entity_counter = compiled.symbols.counter("E").unwrap();
    let house_counter = compiled.symbols.counter("H").unwrap();
    let mut sim = Sim::try_new(compiled.rules, 1).unwrap();
    sim.step(&[spawn(0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    assert!(!sim.has_tag(ScopeTarget::Entity(entity), tag));
    assert!(sim.has_tag(ScopeTarget::House(HouseId(0)), result));
    assert_eq!(
        sim.counter(ScopeTarget::Entity(entity), entity_counter),
        Some(3)
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), house_counter),
        Some(4)
    );
}
#[test]
fn conflicting_counter_assignments_reject_the_bucket_and_reset_uses_initial() {
    let input = "\
[Counter:Amount]\nScope=Entity\nMin=0\nMax=10\nInitial=3\n\
[Counter:Signal]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Tag:Submitted]\n[Entity:Unit]\nEvents=First,Second,Reset\n\
[Event:First]\nEvent=OnSpawn\nEffect=Eff_SetCounter(Self,Amount,7),Eff_SetTag(Self,Submitted,yes)\n\
[Event:Second]\nEvent=OnSpawn\nEffect=Eff_SetCounter(Self,Amount,6)\n\
[Event:Reset]\nEvent=OnCounterChanged(Signal)\nEffect=Eff_ResetCounter(Self,Amount)\n";
    let compiled = engine_schema::compile_ini("counter-writes.ini", input).unwrap();
    let amount = compiled.symbols.counter("Amount").unwrap();
    let signal = compiled.symbols.counter("Signal").unwrap();
    let tag = compiled.symbols.tag("Submitted").unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(0),
            y: SimFixed::from_bits(0),
        },
    }])
    .unwrap();
    let target = ScopeTarget::Entity(sim.entities().next().unwrap());
    assert!(sim.diagnostics().iter().any(|diagnostic| {
        diagnostic.kind == engine_sim::DiagnosticKind::ConflictingCounterWrites
    }));
    assert_eq!(sim.counter(target, amount), Some(3));
    assert!(!sim.has_tag(target, tag));
    sim.step(&[Command::AddCounter {
        target,
        counter: amount,
        delta: 3,
    }])
    .unwrap();
    assert_eq!(sim.counter(target, amount), Some(6));
    sim.step(&[Command::AddCounter {
        target,
        counter: signal,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.counter(target, amount), Some(3));
}
