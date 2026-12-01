// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::{CounterId, compile_ini};
use engine_sim::{AllianceId, Command, EntityId, HouseId, Position, ScopeTarget, Sim, StepError};

fn spawn(template: engine_schema::TemplateId) -> Command {
    Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_int(0),
            y: SimFixed::from_int(0),
        },
    }
}

fn change(entity: EntityId, counter: CounterId, delta: i64) -> Command {
    Command::AddCounter {
        target: ScopeTarget::Entity(entity),
        counter,
        delta,
    }
}

#[test]
fn derived_scope_selects_the_modified_subject_and_has_no_parent_actor() {
    for (scope, actor, target, absent) in [
        (
            "House",
            "OwnerHouse",
            ScopeTarget::House(HouseId(0)),
            "Self",
        ),
        (
            "Ally",
            "OwnerAlliance",
            ScopeTarget::Ally(AllianceId(0)),
            "OwnerHouse",
        ),
        ("Global", "Global", ScopeTarget::Global, "OwnerAlliance"),
    ] {
        let ini = format!(
            "[Tag:Seen]\n[Tag:Leaked]\n[Counter:C]\nScope={scope}\nMin=0\nMax=2\nInitial=0\n\
            [Entity:Drone]\nEvents=Start,WrongTemplate\n\
            [Event:Start]\nEvent=OnSpawn\nEffect=Eff_AddCounter({actor},C,1)\n\
            [Event:WrongTemplate]\nEvent=OnCounterChanged(C)\nEffect=Eff_SetTag(Global,Leaked,true)\n\
            [Event:WrongContext]\nGlobal=yes\nEvent=OnCounterChanged(C)\nCondition=Cond_HasTag({absent},Seen,false)\nEffect=Eff_SetTag(Global,Leaked,true)\n\
            [Event:RightContext]\nGlobal=yes\nEvent=OnCounterChanged(C)\nEffect=Eff_SetTag({actor},Seen,true)\n"
        );
        let compiled = compile_ini("scope.ini", &ini).unwrap();
        let (symbols, rules) = (compiled.symbols, compiled.rules);
        let counter = symbols.counter("C").unwrap();
        let leaked = symbols.tag("Leaked").unwrap();
        let seen = symbols.tag("Seen").unwrap();
        let mut sim = Sim::new(rules, 2);
        sim.step(&[spawn(symbols.template("Drone").unwrap())])
            .unwrap();
        assert_eq!(sim.counter(target, counter), Some(1), "{scope}");
        assert!(sim.has_tag(target, seen), "{scope}");
        assert!(!sim.has_tag(ScopeTarget::Global, leaked), "{scope}");
    }
}

const TIMERS: &str = "
[Tag:Ready]
[Counter:Control]
Scope=Entity
Min=0
Max=10
Initial=0
[Counter:Pulses]
Scope=Entity
Min=0
Max=99
Initial=0
[Counter:Ticks]
Scope=Global
Min=0
Max=99
Initial=0
[Entity:Drone]
Events=SpawnSignal,ResetSignal,Signal,Periodic
[Entity:Idle]
[Condition:Enabled]
Op=Cond_HasTag(Self,Ready)
[Event:SpawnSignal]
Event=OnSpawn
Effect=Eff_SetTag(Self,Ready,true),Eff_SignalAfter(Self,Signal,2)
[Event:ResetSignal]
Event=OnCounterChanged(Control)
Effect=Eff_SignalAfterIf(Self,Signal,2,Enabled)
[Event:Signal]
Event=OnCustomSignal(Signal)
Condition=Cond_HasTag(Self,Ready)
Effect=Eff_AddCounter(Self,Pulses,10)
[Event:Periodic]
Event=OnPeriodicTick(2)
Effect=Eff_AddCounter(Self,Pulses,1)
[Event:MatchClock]
Global=yes
Event=OnPeriodicTick(2)
Effect=Eff_AddCounter(Global,Ticks,1)
";

#[test]
fn due_frame_reset_wins_and_periodic_timers_use_their_own_phase() {
    let compiled = compile_ini("timers.ini", TIMERS).unwrap();
    let (symbols, rules) = (compiled.symbols, compiled.rules);
    let control = symbols.counter("Control").unwrap();
    let pulses = symbols.counter("Pulses").unwrap();
    let ticks = symbols.counter("Ticks").unwrap();
    let mut sim = Sim::new(rules, 1);
    sim.step(&[spawn(symbols.template("Drone").unwrap())])
        .unwrap();
    let entity = sim.entities().next().unwrap();
    let subject = ScopeTarget::Entity(entity);
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(subject, pulses), Some(0));
    assert_eq!(sim.counter(ScopeTarget::Global, ticks), Some(1));
    sim.step(&[change(entity, control, 1)]).unwrap();
    assert_eq!(sim.counter(subject, pulses), Some(1));
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(subject, pulses), Some(12));
    assert_eq!(sim.counter(ScopeTarget::Global, ticks), Some(2));
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(subject, pulses), Some(13));
}

#[test]
fn timer_deadlines_are_hashed_and_despawn_cancels_them_before_reuse() {
    let compiled = compile_ini("timers.ini", TIMERS).unwrap();
    let (symbols, rules) = (compiled.symbols, compiled.rules);
    let control = symbols.counter("Control").unwrap();
    let pulses = symbols.counter("Pulses").unwrap();
    let mut a = Sim::new(rules.clone(), 1);
    let mut b = Sim::new(rules, 1);
    let setup = [spawn(symbols.template("Drone").unwrap())];
    a.step(&setup).unwrap();
    b.step(&setup).unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
    let old = a.entities().next().unwrap();
    a.step(&[]).unwrap();
    b.step(&[change(old, control, 1), change(old, control, -1)])
        .unwrap();
    assert_eq!(
        a.counter(ScopeTarget::Entity(old), control),
        b.counter(ScopeTarget::Entity(old), control)
    );
    assert_ne!(a.state_hash(), b.state_hash());
    let reuse = [
        Command::Despawn { entity: old },
        spawn(symbols.template("Idle").unwrap()),
    ];
    a.step(&reuse).unwrap();
    b.step(&reuse).unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
    let replacement = a.entities().next().unwrap();
    a.step(&[]).unwrap();
    assert_eq!(a.counter(ScopeTarget::Entity(replacement), pulses), Some(0));
    assert_eq!(
        a.step(&[change(old, control, 1)]),
        Err(StepError::InvalidEntity(old))
    );
}

#[test]
fn simultaneous_signal_rules_share_one_pre_state() {
    fn run(first: &str, second: &str) -> bool {
        let ini = format!(
            "[Tag:Gate]\n[Tag:Seen]\n[Entity:Drone]\nEvents=Start,{first},{second}\n\
            [Event:Start]\nEvent=OnSpawn\nEffect=Eff_SignalAfter(Self,{first},1),Eff_SignalAfter(Self,{second},1)\n\
            [Event:{first}]\nEvent=OnCustomSignal({first})\nEffect=Eff_SetTag(Self,Gate,true)\n\
            [Event:{second}]\nEvent=OnCustomSignal({second})\nCondition=Cond_HasTag(Self,Gate,false)\nEffect=Eff_SetTag(Self,Seen,true)\n"
        );
        let compiled = compile_ini("simultaneous.ini", &ini).unwrap();
        let seen = compiled.symbols.tag("Seen").unwrap();
        let mut sim = Sim::new(compiled.rules, 1);
        sim.step(&[spawn(compiled.symbols.template("Drone").unwrap())])
            .unwrap();
        sim.step(&[]).unwrap();
        sim.has_tag(ScopeTarget::Entity(sim.entities().next().unwrap()), seen)
    }
    assert!(run("A", "Z"));
    assert!(run("Z", "A"));
}

#[test]
fn signal_target_must_have_a_matching_subscription() {
    let valid = TIMERS.replace(
        "Eff_SignalAfter(Self,Signal,2)",
        "Eff_SignalAfter(Global,GlobalPulse,1)",
    ) + "\n[Event:GlobalPulse]\nGlobal=yes\nEvent=OnCustomSignal(GlobalPulse)\nEffect=Eff_AddCounter(Global,Ticks,10)\n";
    let compiled = compile_ini("scope.ini", &valid).unwrap();
    let ticks = compiled.symbols.counter("Ticks").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[spawn(compiled.symbols.template("Drone").unwrap())])
        .unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(ScopeTarget::Global, ticks), Some(11));

    for (source_section, invalid) in [
        (
            "Event:SpawnSignal",
            valid.replace(
                "Eff_SignalAfter(Global,GlobalPulse,1)",
                "Eff_SignalAfter(Global,Signal,1)",
            ),
        ),
        (
            "Event:MatchClock",
            valid.replace(
                "Eff_AddCounter(Global,Ticks,1)",
                "Eff_SignalAfter(Self,Signal,1)",
            ),
        ),
    ] {
        let compiled = compile_ini("scope.ini", &invalid).unwrap();
        let Err(error) = Sim::try_new(compiled.rules, 1) else {
            panic!("accepted wrong timer subject in {source_section}");
        };
        let [engine_sim::RuntimeUnsupported::Event(source)] =
            error.unsupported_operations.as_slice()
        else {
            panic!("unexpected errors: {error:?}");
        };
        assert_eq!(
            compiled.symbols.event_location(*source).unwrap().section,
            source_section
        );
    }
}

#[test]
fn frame_budget_rejects_the_whole_bucket_and_consumes_due_one_shots() {
    use engine_sim::{DiagnosticKind, MAX_FRAME_DERIVED_EVENTS};
    let ini = "
[Tag:Partial]
[Counter:A]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:B]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:SignalCount]
Scope=Global
Min=0
Max=10
Initial=0
[Counter:TickCount]
Scope=Global
Min=0
Max=10
Initial=0
[Entity:BurnOne]
Events=One
[Entity:BurnTwo]
Events=Two
[Entity:Clock]
Events=Arm
[Event:One]
Event=OnSpawn
Effect=Eff_AddCounter(Self,A,1)
[Event:Two]
Event=OnSpawn
Effect=Eff_SetTag(Self,Partial,true),Eff_AddCounter(Self,A,1),Eff_AddCounter(Self,B,1)
[Event:Arm]
Event=OnSpawn
Effect=Eff_SignalAfter(Global,Pulse,1)
[Event:Pulse]
Global=yes
Event=OnCustomSignal(Pulse)
Effect=Eff_AddCounter(Global,SignalCount,1)
[Event:Tick]
Global=yes
Event=OnPeriodicTick(1)
Effect=Eff_AddCounter(Global,TickCount,1)
";
    let compiled = compile_ini("budgets.ini", ini).unwrap();
    let (symbols, rules) = (compiled.symbols, compiled.rules);
    let tick_count = symbols.counter("TickCount").unwrap();
    let signal_count = symbols.counter("SignalCount").unwrap();
    let mut sim = Sim::new(rules, 1);
    sim.step(&[spawn(symbols.template("Clock").unwrap())])
        .unwrap();
    assert_eq!(sim.counter(ScopeTarget::Global, tick_count), Some(1));
    let mut inputs =
        vec![spawn(symbols.template("BurnOne").unwrap()); MAX_FRAME_DERIVED_EVENTS - 1];
    inputs.push(spawn(symbols.template("BurnTwo").unwrap()));
    sim.step(&inputs).unwrap();
    let subject = ScopeTarget::Entity(sim.entities().last().unwrap());
    assert_eq!(sim.diagnostics().len(), 1);
    assert_eq!(sim.diagnostics()[0].kind, DiagnosticKind::FrameEventLimit);
    assert!(!sim.has_tag(subject, symbols.tag("Partial").unwrap()));
    for name in ["A", "B"] {
        assert_eq!(
            sim.counter(subject, symbols.counter(name).unwrap()),
            Some(0)
        );
    }
    assert_eq!(sim.counter(ScopeTarget::Global, tick_count), Some(1));
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(ScopeTarget::Global, tick_count), Some(2));
    assert_eq!(sim.counter(ScopeTarget::Global, signal_count), Some(0));
}
