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
fn extending_an_active_timer_changes_its_deadline_and_count_clears_on_reuse() {
    let compiled = compile_ini(
        "timer-lifetime.ini",
        "
[Tag:Fired]
[Tag:Leaked]
[Counter:Extend]
Scope=Entity
Min=0
Max=1
Initial=0
[Entity:Unit]
Events=Start,Extend,Pulse,LeakCheck
[Event:Start]
Event=OnSpawn
Effect=Eff_ResetTimer(Self,Pulse,2)
[Event:Extend]
Event=OnCounterChanged(Extend)
Effect=Eff_AddTimerDuration(Self,Pulse,2)
[Event:Pulse]
Event=OnCustomSignal(Pulse)
Condition=Cond_TriggeredTimesGTE(Self,Pulse,1)
Effect=Eff_SetTag(Self,Fired,true)
[Event:LeakCheck]
Event=OnSpawn
Condition=Cond_TriggeredTimesGTE(Self,Pulse,1)
Effect=Eff_SetTag(Global,Leaked,true)
",
    )
    .unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let extend = compiled.symbols.counter("Extend").unwrap();
    let fired = compiled.symbols.tag("Fired").unwrap();
    let leaked = compiled.symbols.tag("Leaked").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[spawn(unit)]).unwrap();
    let old = sim.entities().next().unwrap();
    sim.step(&[change(old, extend, 1)]).unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert!(!sim.has_tag(ScopeTarget::Entity(old), fired));
    sim.step(&[]).unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(old), fired));
    sim.step(&[Command::Despawn { entity: old }, spawn(unit)])
        .unwrap();
    assert!(!sim.has_tag(ScopeTarget::Global, leaked));
    let new = sim.entities().next().unwrap();
    assert_ne!(old, new);
    assert!(!sim.has_tag(ScopeTarget::Entity(new), fired));
}

#[test]
fn named_boolean_conditions_use_current_subject_and_house_tag_index() {
    let ini = "
[Tag:HouseReady]
[Tag:Result]
[Entity:Drone]
Events=Start,Check
[Condition:House]
Op=Cond_HasTag(OwnerHouse,HouseReady)
[Condition:Alive]
Op=Cond_EntityAlive(Self)
[Condition:MissingSource]
Op=Cond_EntityAlive(Source)
[Condition:NoSource]
Not=MissingSource
[Condition:Either]
Any=MissingSource,Alive
[Condition:AllReady]
All=House,Either,NoSource
[Counter:C]
Scope=Entity
Min=0
Max=10
Initial=0
[Event:Start]
Event=OnSpawn
Effect=Eff_SetTag(OwnerHouse,HouseReady,true),Eff_AddCounter(Self,C,1)
[Event:Check]
Event=OnCounterChanged(C)
Condition=AllReady
Effect=Eff_SetTag(Self,Result,true)
";
    let compiled = compile_ini("named.ini", ini).unwrap();
    let tag = compiled.symbols.tag("Result").unwrap();
    let template = compiled.symbols.template("Drone").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[spawn(template)]).unwrap();
    let entity = sim.entities().next().unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(entity), tag));
}

#[test]
fn oversized_condition_expansion_is_rejected_at_initialization() {
    let mut ini = String::from(
        "[Entity:Drone]\nEvents=E\n[Event:E]\nEvent=OnSpawn\nCondition=C13\n[Condition:C0]\nOp=Cond_Always\n",
    );
    for i in 1..=13 {
        ini.push_str(&format!("[Condition:C{i}]\nAll=C{},C{}\n", i - 1, i - 1));
    }
    let compiled = compile_ini("bounded-conditions.ini", &ini).unwrap();
    let error = Sim::try_new(compiled.rules, 1).err().unwrap();
    assert_eq!(
        error.unsupported_operations,
        [engine_sim::RuntimeUnsupported::Event(
            engine_schema::EventId(0)
        )]
    );
}

#[test]
fn timer_writes_merge_and_counts_track_only_dispatched_signals() {
    let ini = "
[Tag:Second]
[Counter:C]
Scope=Entity
Min=0
Max=10
Initial=0
[Entity:Drone]
Events=Start,Pulse,Reschedule
[Event:Start]
Event=OnSpawn
Effect=Eff_ResetTimer(Self,Pulse,5),Eff_ResetTimer(Self,Pulse,1),Eff_AddTimerDuration(Self,Pulse,2)
[Event:Pulse]
Event=OnCustomSignal(Pulse)
Condition=Cond_TriggeredTimesGTE(Self,Pulse,1)
Effect=Eff_AddCounter(Self,C,1)
[Event:Reschedule]
Event=OnCounterChanged(C)
Effect=Eff_ResetTimer(Self,Pulse,1),Eff_CancelTimer(Self,Pulse),Eff_AddTimerDuration(Self,Pulse,5)
";
    let compiled = compile_ini("timer-merge.ini", ini).unwrap();
    let template = compiled.symbols.template("Drone").unwrap();
    let counter = compiled.symbols.counter("C").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[spawn(template)]).unwrap();
    let entity = sim.entities().next().unwrap();
    let subject = ScopeTarget::Entity(entity);
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(subject, counter), Some(0));
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(subject, counter), Some(1));
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(subject, counter), Some(1));
}

#[test]
fn modifiers_merge_by_source_and_clear_on_removal_and_slot_reuse() {
    let ini = "
[Counter:C]
Scope=Entity
Min=0
Max=10
Initial=0
[Entity:Drone]
Events=Start,Remove
[Entity:Idle]
[Event:Start]
Event=OnSpawn
Effect=Eff_SetModifier(Self,Self,WeaponDamage,2),Eff_SetModifier(Self,Self,WeaponDamage,1.5),Eff_SetModifier(Self,Self,MoveSpeed,0.5)
[Event:Remove]
Event=OnCounterChanged(C)
Effect=Eff_SetModifier(Self,Self,WeaponDamage,3),Eff_RemoveModifier(Self,Self,WeaponDamage)
";
    let compiled = compile_ini("modifiers.ini", ini).unwrap();
    let drone = compiled.symbols.template("Drone").unwrap();
    let idle = compiled.symbols.template("Idle").unwrap();
    let counter = compiled.symbols.counter("C").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[spawn(drone)]).unwrap();
    let entity = sim.entities().next().unwrap();
    use engine_schema::ModifierKind::{MoveSpeed, WeaponDamage};
    assert_eq!(sim.modifier_factor(entity, WeaponDamage), Some(3_i64 << 31));
    assert_eq!(sim.modifier_factor(entity, MoveSpeed), Some(1_i64 << 31));
    sim.step(&[change(entity, counter, 1)]).unwrap();
    assert_eq!(sim.modifier_factor(entity, WeaponDamage), Some(1_i64 << 32));
    sim.step(&[Command::Despawn { entity }, spawn(idle)])
        .unwrap();
    let replacement = sim.entities().next().unwrap();
    assert_eq!(sim.modifier_factor(entity, MoveSpeed), None);
    assert_eq!(
        sim.modifier_factor(replacement, MoveSpeed),
        Some(1_i64 << 32)
    );
}

#[test]
fn cancelled_timer_is_not_counted_before_later_dispatches() {
    let ini = "
[Tag:Twice]
[Counter:Control]
Scope=Entity
Min=0
Max=10
Initial=0
[Counter:Hits]
Scope=Entity
Min=0
Max=10
Initial=0
[Entity:Drone]
Events=Start,Change,Count,Second
[Event:Start]
Event=OnSpawn
Effect=Eff_ResetTimer(Self,Count,1),Eff_CancelTimer(Self,Count)
[Event:Change]
Event=OnCounterChanged(Control)
Effect=Eff_ResetTimer(Self,Count,2)
[Event:Count]
Event=OnCustomSignal(Count)
Effect=Eff_AddCounter(Self,Hits,1)
[Event:Second]
Event=OnCustomSignal(Count)
Condition=Cond_TriggeredTimesGTE(Self,Count,2)
Effect=Eff_SetTag(Self,Twice,true)
";
    let compiled = compile_ini("cancel-count.ini", ini).unwrap();
    let template = compiled.symbols.template("Drone").unwrap();
    let control = compiled.symbols.counter("Control").unwrap();
    let hits = compiled.symbols.counter("Hits").unwrap();
    let twice = compiled.symbols.tag("Twice").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[spawn(template)]).unwrap();
    let entity = sim.entities().next().unwrap();
    let subject = ScopeTarget::Entity(entity);
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(subject, hits), Some(0));
    sim.step(&[change(entity, control, 1)]).unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(subject, hits), Some(1));
    assert!(!sim.has_tag(subject, twice));
    sim.step(&[change(entity, control, 1)]).unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(subject, hits), Some(2));
    assert!(sim.has_tag(subject, twice));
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
    use engine_sim::{DiagnosticKind, MAX_FRAME_DERIVED_EVENTS, RuleTraceEvent, TraceBudget};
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
    sim.set_rule_trace_enabled(true);
    sim.step(&[spawn(symbols.template("Clock").unwrap())])
        .unwrap();
    assert!(sim.rule_trace().iter().any(|record| record.context.subject
        == Some(ScopeTarget::Global)
        && matches!(
            record.event,
            RuleTraceEvent::Bucket {
                trigger: Some(engine_schema::EventKind::PeriodicTick(1)),
                ..
            }
        )));
    assert_eq!(sim.counter(ScopeTarget::Global, tick_count), Some(1));
    let mut inputs =
        vec![spawn(symbols.template("BurnOne").unwrap()); MAX_FRAME_DERIVED_EVENTS - 1];
    inputs.push(spawn(symbols.template("BurnTwo").unwrap()));
    sim.step(&inputs).unwrap();
    let subject = ScopeTarget::Entity(sim.entities().last().unwrap());
    assert_eq!(sim.diagnostics().len(), 1);
    assert_eq!(sim.diagnostics()[0].kind, DiagnosticKind::FrameEventLimit);
    assert!(sim.rule_trace_dropped() > 0);
    assert!(
        sim.rule_trace()
            .iter()
            .any(|record| record.context.subject == Some(subject)
                && matches!(
                    record.event,
                    RuleTraceEvent::BucketRejected {
                        rule: Some(_),
                        kind: DiagnosticKind::FrameEventLimit
                    }
                ))
    );
    assert!(
        sim.rule_trace()
            .iter()
            .any(|record| record.event == RuleTraceEvent::Budget(TraceBudget::FrameEvents))
    );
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

#[test]
fn a_paused_signal_keeps_only_remaining_time_and_resets_clear_pause() {
    let ini = r#"
[Tag:Fired]
[Counter:Step]
Scope=Entity
Min=0
Max=10
Initial=0
[Entity:Unit]
Events=Start,Freeze,More,Resume,Pulse
[Event:Start]
Event=OnSpawn
Effect=Eff_ResetTimer(Self,Pulse,5)
[Event:Freeze]
Event=OnCounterChanged(Step)
Condition=Cond_ValueGTE(Counter(Self,Step),1),Cond_ValueLT(Counter(Self,Step),2)
Effect=Eff_SetTimerPaused(Self,Pulse,true)
[Event:More]
Event=OnCounterChanged(Step)
Condition=Cond_ValueGTE(Counter(Self,Step),2),Cond_ValueLT(Counter(Self,Step),3)
Effect=Eff_AddTimerDuration(Self,Pulse,2),Eff_SetTimerPaused(Self,Pulse,true)
[Event:Resume]
Event=OnCounterChanged(Step)
Condition=Cond_ValueGTE(Counter(Self,Step),3),Cond_ValueLT(Counter(Self,Step),4)
Effect=Eff_SetTimerPaused(Self,Pulse,false)
[Event:Pulse]
Event=OnCustomSignal(Pulse)
Effect=Eff_SetTag(Self,Fired,true)
"#;
    for (resume, wait) in [
        ("Eff_SetTimerPaused(Self,Pulse,false)", 6),
        ("Eff_ResetTimer(Self,Pulse,3)", 3),
    ] {
        let compiled = compile_ini(
            "held.ini",
            &ini.replace("Eff_SetTimerPaused(Self,Pulse,false)", resume),
        )
        .unwrap();
        let mut sim = Sim::new(compiled.rules, 1);
        sim.step(&[spawn(compiled.symbols.template("Unit").unwrap())])
            .unwrap();
        let id = sim.entities().next().unwrap();
        let fired = compiled.symbols.tag("Fired").unwrap();
        let advance = || change(id, compiled.symbols.counter("Step").unwrap(), 1);
        for _ in 0..2 {
            sim.step(&[advance()]).unwrap();
            for _ in 0..12 {
                sim.step(&[]).unwrap();
            }
            assert!(!sim.has_tag(ScopeTarget::Entity(id), fired));
        }
        sim.step(&[advance()]).unwrap();
        for _ in 0..wait {
            assert!(!sim.has_tag(ScopeTarget::Entity(id), fired));
            sim.step(&[]).unwrap();
        }
        assert!(sim.has_tag(ScopeTarget::Entity(id), fired));
    }
}
