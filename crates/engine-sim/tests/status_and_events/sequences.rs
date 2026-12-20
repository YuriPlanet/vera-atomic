// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::{EventId, RuleKind, compile_ini};
use engine_sim::{Command, HouseId, Position, RuntimeUnsupported, ScopeTarget, Sim};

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

#[test]
fn concurrent_lanes_share_prestate_and_ignore_event_names() {
    let ini = "[Tag:Flag]\n[Counter:C]\nScope=Entity\nMin=0\nMax=9\nInitial=0\n\
[Entity:Unit]\nEvents=First,Second\n\
[Event:First]\nEvent=OnSpawn\nCondition=Cond_ValueLT(Counter(Self,C),1)\nEffect=Left\n\
[Event:Second]\nEvent=OnSpawn\nCondition=Cond_ValueLT(Counter(Self,C),1)\nEffect=Right\n\
[Effect:Left]\nSequence=Mark,Inc\n[Effect:Right]\nSequence=Clear,Inc\n\
[Effect:Mark]\nOp=Eff_SetTag(Self,Flag,true)\n[Effect:Clear]\nOp=Eff_SetTag(Self,Flag,false)\n\
[Effect:Inc]\nOp=Eff_AddCounter(Self,C,1)\n";
    for input in [
        ini.to_owned(),
        ini.replace("First", "Zulu").replace("Second", "Alpha"),
    ] {
        let c = compile_ini("lanes.ini", &input).unwrap();
        let unit = c.symbols.template("Unit").unwrap();
        let counter = c.symbols.counter("C").unwrap();
        let flag = c.symbols.tag("Flag").unwrap();
        let mut sim = Sim::try_new(c.rules, 1).unwrap();
        sim.step(&[spawn(unit)]).unwrap();
        let target = ScopeTarget::Entity(sim.entities().next().unwrap());
        assert!(!sim.has_tag(target, flag));
        assert_eq!(sim.counter(target, counter), Some(2));
        assert!(sim.diagnostics().is_empty());
    }
}

#[test]
fn stage_waits_for_damage_and_descendant_events() {
    let ini = "[Tag:Hurt]\n[Tag:Observed]\n[Counter:Step]\nScope=Entity\nMin=0\nMax=2\nInitial=0\n\
[Entity:Unit]\nVitality.MaxHP=100\nEvents=Start,OnHit,After\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Main\n\
[Event:OnHit]\nEvent=OnPostTakeDamage\nEffect=Child\n\
[Event:After]\nEvent=OnCounterChanged(Step)\nCondition=Cond_HasTag(Self,Hurt)\nEffect=Eff_SetTag(Self,Observed,true)\n\
[Effect:Main]\nSequence=Hit,Next\n[Effect:Child]\nSequence=ChildFirst,ChildMark\n[Effect:ChildFirst]\nOp=Eff_SetTag(Self,Hurt,false)\n[Effect:ChildMark]\nOp=Eff_SetTag(Self,Hurt,true)\n[Effect:Hit]\nOp=Eff_DealDamage(Self,20)\n\
[Effect:Next]\nOp=Eff_AddCounter(Self,Step,1)\n";
    let c = compile_ini("damage-stage.ini", ini).unwrap();
    let unit = c.symbols.template("Unit").unwrap();
    let observed = c.symbols.tag("Observed").unwrap();
    let mut sim = Sim::try_new(c.rules, 1).unwrap();
    sim.step(&[spawn(unit)]).unwrap();
    let id = sim.entities().next().unwrap();
    assert_eq!(sim.health(id), Some((80, 100)));
    assert!(sim.has_tag(ScopeTarget::Entity(id), observed));
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn due_timer_direct_damage_settles_in_the_same_frame() {
    let ini = "[Entity:Unit]\nVitality.MaxHP=100\nEvents=Start,Pulse\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Eff_SignalAfter(Self,Pulse,2)\n\
[Event:Pulse]\nEvent=OnCustomSignal(Pulse)\nEffect=Eff_DealDamage(Self,20)\n";
    let c = compile_ini("timer-damage.ini", ini).unwrap();
    let unit = c.symbols.template("Unit").unwrap();
    let mut sim = Sim::try_new(c.rules, 1).unwrap();
    sim.step(&[spawn(unit)]).unwrap();
    let id = sim.entities().next().unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(id), Some((100, 100)));
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(id), Some((80, 100)));
}

fn event_id(c: &engine_schema::Compilation, name: &str) -> EventId {
    EventId(
        c.symbols
            .iter()
            .find(|s| s.kind == RuleKind::Event && s.name == name)
            .unwrap()
            .id,
    )
}

#[test]
fn staged_synchronous_damage_adjustments_are_rejected_with_event_id() {
    for (event, operation) in [
        ("OnPreFatalDamage", "Eff_PreventDeath()"),
        ("OnPreTakeDamage", "Eff_SetDamage(0)"),
    ] {
        let ini = format!(
            "[Counter:Shield]\nScope=Entity\nMin=0\nMax=10\nInitial=10\n[Entity:Unit]\nVitality.MaxHP=100\nEvents=Hook\n[Event:Hook]\nEvent={event}\nEffect=Alias\n[Effect:Alias]\nOp=Outer\n[Effect:Outer]\nSequence=Inner\n[Effect:Inner]\nSequence=Leaf\n[Effect:Leaf]\nOp={operation}\n"
        );
        let c = compile_ini("unsupported-stage.ini", &ini).unwrap();
        let expected = RuntimeUnsupported::Event(event_id(&c, "Hook"));
        let error = Sim::try_new(c.rules, 1)
            .err()
            .expect("staged synchronous hook must be rejected");
        assert!(error.unsupported_operations.contains(&expected));
    }
}

#[test]
fn named_graph_rejects_long_path_and_accepts_shared_dag() {
    fn input(count: usize, shared: bool) -> String {
        let mut ini = String::from(
            "[Entity:Unit]\nEvents=Start\n[Event:Start]\nEvent=OnSpawn\nEffect=E0000\n",
        );
        for i in 0..count {
            if i + 1 == count {
                ini.push_str(&format!(
                    "[Effect:E{i:04}]\nOp=Eff_SetTag(Self,Unit,true)\n"
                ));
            } else if shared {
                ini.push_str(&format!(
                    "[Effect:E{i:04}]\nSequence=E{next:04},E{next:04}\n",
                    next = i + 1
                ));
            } else {
                ini.push_str(&format!("[Effect:E{i:04}]\nOp=E{next:04}\n", next = i + 1));
            }
        }
        ini
    }
    let dag = compile_ini("dag.ini", &input(40, true)).unwrap();
    assert!(Sim::try_new(dag.rules, 1).is_ok());
    let accepted = compile_ini("limit.ini", &input(4096, false)).unwrap();
    assert!(Sim::try_new(accepted.rules, 1).is_ok());
    let rejected = compile_ini("over-limit.ini", &input(4097, false)).unwrap();
    let expected = RuntimeUnsupported::Event(event_id(&rejected, "Start"));
    let error = Sim::try_new(rejected.rules, 1)
        .err()
        .expect("overlong path must be rejected");
    assert!(error.unsupported_operations.contains(&expected));
}
#[test]
fn depth_fuse_discards_entire_stage_and_preserves_committed_stages() {
    let mut stages = vec!["Mark"; usize::from(engine_sim::MAX_EVENT_DEPTH) - 1];
    stages.extend(["Discard", "Never"]);
    let ini = format!(
        "[Tag:Early]\n[Tag:Failed]\n[Tag:Late]\n[Entity:Unit]\nEvents=Start\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Main\n[Effect:Main]\nSequence={}\n\
[Effect:Mark]\nOp=Eff_SetTag(Self,Early,true)\n[Effect:Discard]\nOp=Eff_SetTag(Self,Failed,true)\n\
[Effect:Never]\nOp=Eff_SetTag(Self,Late,true)\n",
        stages.join(",")
    );
    let c = compile_ini("depth-stage.ini", &ini).unwrap();
    let unit = c.symbols.template("Unit").unwrap();
    let early = c.symbols.tag("Early").unwrap();
    let failed = c.symbols.tag("Failed").unwrap();
    let late = c.symbols.tag("Late").unwrap();
    let mut sim = Sim::try_new(c.rules, 1).unwrap();
    sim.step(&[spawn(unit)]).unwrap();
    let target = ScopeTarget::Entity(sim.entities().next().unwrap());
    assert!(sim.has_tag(target, early));
    assert!(!sim.has_tag(target, failed));
    assert!(!sim.has_tag(target, late));
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == engine_sim::DiagnosticKind::DepthLimit)
    );
}

#[test]
fn dead_subject_is_skipped_while_global_continues_and_reused_slot_is_clean() {
    let ini = "[Tag:Leaked]\n[Tag:Finished]\n[Entity:Victim]\nVitality.MaxHP=10\nEvents=Start\n\
[Entity:Replacement]\n[Event:Start]\nEvent=OnSpawn\nEffect=Main\n\
[Effect:Main]\nSequence=Kill,Stale,Finish\n[Effect:Kill]\nOp=Eff_DealDamage(Self,20)\n\
[Effect:Stale]\nOp=Eff_SetTag(Self,Leaked,true)\n[Effect:Finish]\nOp=Eff_SetTag(Global,Finished,true)\n";
    let c = compile_ini("dead-subject.ini", ini).unwrap();
    let victim = c.symbols.template("Victim").unwrap();
    let replacement = c.symbols.template("Replacement").unwrap();
    let leaked = c.symbols.tag("Leaked").unwrap();
    let finished = c.symbols.tag("Finished").unwrap();
    let mut sim = Sim::try_new(c.rules, 1).unwrap();
    sim.step(&[spawn(victim)]).unwrap();
    assert_eq!(sim.entities().count(), 0);
    assert!(sim.has_tag(ScopeTarget::Global, finished));
    sim.step(&[spawn(replacement)]).unwrap();
    let id = sim.entities().next().unwrap();
    assert!(!sim.has_tag(ScopeTarget::Entity(id), leaked));
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn every_staged_leaf_is_checked_even_when_an_earlier_leaf_is_supported() {
    let ini = "[Entity:Unit]\nEvents=Start\n[Event:Start]\nEvent=OnSpawn\nEffect=Main\n\
[Effect:Main]\nSequence=Mark,Unsupported\n[Effect:Mark]\nOp=Eff_SetTag(Self,Unit,true)\n\
[Effect:Unsupported]\nOp=Eff_SpawnEntity(Unit)\n";
    let c = compile_ini("unsupported-leaf.ini", ini).unwrap();
    let expected = RuntimeUnsupported::Event(event_id(&c, "Start"));
    let error = Sim::try_new(c.rules, 1)
        .err()
        .expect("all staged leaves must be checked");
    assert!(error.unsupported_operations.contains(&expected));
}

#[test]
fn startup_and_first_stage_descendants_finish_before_parent_continues() {
    for nested_in_parent in [false, true] {
        let (start, parent) = if nested_in_parent {
            ("Parent", "Increment,Check")
        } else {
            ("Eff_AddCounter(Global,C,1),Parent", "Check")
        };
        let ini = format!(
            "[Tag:ChildFirst]\n[Tag:ChildFinished]\n[Tag:Observed]\n\
[Counter:C]\nScope=Global\nMin=0\nMax=1\nInitial=0\n\
[Entity:Unit]\nEvents=Start\n[Event:Start]\nEvent=OnSpawn\nEffect={start}\n\
[Event:Changed]\nGlobal=yes\nEvent=OnCounterChanged(C)\nEffect=Child\n\
[Event:Done]\nGlobal=yes\nEvent=OnCustomSignal(Done)\nEffect=Eff_SetTag(Global,Observed,true)\n\
[Condition:FirstReady]\nOp=Cond_HasTag(Global,ChildFirst)\n\
[Condition:FinishedReady]\nOp=Cond_HasTag(Global,ChildFinished)\n\
[Condition:Ready]\nAll=FirstReady,FinishedReady\n\
[Effect:Parent]\nSequence={parent}\n[Effect:Increment]\nOp=Eff_AddCounter(Global,C,1)\n\
[Effect:Check]\nOp=Eff_SignalAfterIf(Global,Done,1,Ready)\n\
[Effect:Child]\nSequence=Mark,Finish\n[Effect:Mark]\nOp=Eff_SetTag(Global,ChildFirst,true)\n\
[Effect:Finish]\nOp=Eff_SetTag(Global,ChildFinished,true)\n"
        );
        let c = compile_ini("startup-barrier.ini", &ini).unwrap();
        let unit = c.symbols.template("Unit").unwrap();
        let first = c.symbols.tag("ChildFirst").unwrap();
        let finished = c.symbols.tag("ChildFinished").unwrap();
        let observed = c.symbols.tag("Observed").unwrap();
        let mut sim = Sim::try_new(c.rules, 1).unwrap();
        sim.step(&[spawn(unit)]).unwrap();
        assert!(
            sim.has_tag(ScopeTarget::Global, first),
            "nested={nested_in_parent}"
        );
        assert!(
            sim.has_tag(ScopeTarget::Global, finished),
            "nested={nested_in_parent}"
        );
        assert!(!sim.has_tag(ScopeTarget::Global, observed));
        sim.step(&[]).unwrap();
        assert!(
            sim.has_tag(ScopeTarget::Global, observed),
            "nested={nested_in_parent}"
        );
        assert!(sim.diagnostics().is_empty());
    }
}

#[test]
fn failed_parallel_lanes_charge_all_named_work_independent_of_event_names() {
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_sim::{DiagnosticKind, HouseSetup};
    use std::sync::Arc;

    // Exhaust generic area work while collecting candidates, before any leaf
    // effects execute, in a root independent of the named-work primer.
    let repeated_area = std::iter::repeat_n("Eff_SearchArea(Self,HeavyArea,Noop)", 3000)
        .collect::<Vec<_>>()
        .join(",");
    let mut priming = vec!["E0000"; 15];
    priming.push("E0006");
    let mut definitions = String::new();
    for i in 0..4096 {
        let op = if i == 4095 {
            "Eff_SetTag(Global,Primed,true)".to_owned()
        } else {
            format!("E{:04}", i + 1)
        };
        definitions.push_str(&format!("[Effect:E{i:04}]\nOp={op}\n"));
    }
    for (area_event, long_event) in [("Alpha", "Zulu"), ("Zulu", "Alpha")] {
        let ini = format!(
            "[Tag:Primed]\n[Tag:ProbeTag]\n[Tag:Absent]\n[Filter:F]\nRequireTags=Absent\n\
[SearchArea:HeavyArea]\nRadius=16\nMaxTargets=8\nTargetFilter=F\n\
[Entity:Heavy]\nEvents=HeavyEvent\n[Entity:Prime]\nEvents=PrimeEvent\n\
[Entity:Compete]\nEvents={area_event},{long_event}\n[Entity:Probe]\nEvents=ProbeEvent\n[Entity:Dummy]\n\
[Event:HeavyEvent]\nEvent=OnSpawn\nEffect={repeated_area}\n\
[Event:PrimeEvent]\nEvent=OnSpawn\nEffect={}\n\
[Event:{area_event}]\nEvent=OnSpawn\nEffect=AreaSequence\n\
[Event:{long_event}]\nEvent=OnSpawn\nEffect=LongSequence\n\
[Event:ProbeEvent]\nEvent=OnSpawn\nEffect=ProbeLeaf\n\
[Effect:AreaSequence]\nSequence=AreaLeaf\n\
[Effect:AreaLeaf]\nOp=Eff_SearchArea(Self,HeavyArea,Noop)\n\
[Effect:Noop]\nOp=Eff_SetTag(Self,Absent,true)\n\
[Effect:LongSequence]\nSequence=E0001\n\
[Effect:ProbeLeaf]\nOp=Eff_SetTag(Self,ProbeTag,true)\n{definitions}",
            priming.join(",")
        );
        let c = compile_ini("parallel-work-fuse.ini", &ini).unwrap();
        let heavy = c.symbols.template("Heavy").unwrap();
        let prime = c.symbols.template("Prime").unwrap();
        let compete = c.symbols.template("Compete").unwrap();
        let probe = c.symbols.template("Probe").unwrap();
        let dummy = c.symbols.template("Dummy").unwrap();
        let primed = c.symbols.tag("Primed").unwrap();
        let tag = c.symbols.tag("ProbeTag").unwrap();
        let probe_event = event_id(&c, "ProbeEvent");
        let map = Arc::new(
            StaticMap::from_cells(
                (0..33)
                    .flat_map(|y| {
                        (0..33).map(move |x| {
                            (
                                CellCoord { x, y },
                                TerrainCell {
                                    ramp: 0,
                                    land_type: 0,
                                    height: 0,
                                    blocked: false,
                                    edges: 15,
                                },
                            )
                        })
                    })
                    .collect(),
            )
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            c.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
        )
        .unwrap();
        let commands: Vec<_> = [heavy, prime, compete, probe, dummy]
            .into_iter()
            .enumerate()
            .map(|(x, template)| Command::Spawn {
                template,
                house: HouseId(0),
                position: Position {
                    x: SimFixed::from_bits((((x as i64) + 16) << 32) + (1_i64 << 31)),
                    y: SimFixed::from_bits((16_i64 << 32) + (1_i64 << 31)),
                },
            })
            .collect();
        sim.step(&commands).unwrap();
        let id = sim.entities().nth(3).unwrap();
        assert!(sim.has_tag(ScopeTarget::Global, primed));
        assert!(
            !sim.has_tag(ScopeTarget::Entity(id), tag),
            "area event {area_event}"
        );
        assert!(
            sim.diagnostics()
                .iter()
                .any(|d| d.kind == DiagnosticKind::AreaWorkLimit)
        );
        assert!(
            sim.diagnostics()
                .iter()
                .any(|d| { d.rule == probe_event && d.kind == DiagnosticKind::EffectWorkLimit }),
            "probe did not exhaust named work when area event was {area_event}"
        );
    }
}

#[test]
fn shared_named_leaf_is_revalidated_for_each_event_context() {
    for (valid, invalid) in [("Alpha", "Zulu"), ("Zulu", "Alpha")] {
        let ini = format!(
            "[Entity:Unit]\nVitality.MaxHP=10\nEvents={valid},{invalid}\n\
[Event:{valid}]\nEvent=OnPreFatalDamage\nEffect=Shared\n\
[Event:{invalid}]\nEvent=OnSpawn\nEffect=Shared\n\
[Effect:Shared]\nOp=Eff_PreventDeath()\n"
        );
        let c = compile_ini("context-memo.ini", &ini).unwrap();
        let expected = RuntimeUnsupported::Event(event_id(&c, invalid));
        let error = Sim::try_new(c.rules, 1)
            .err()
            .expect("spawn hook must be rejected");
        assert_eq!(error.unsupported_operations, vec![expected]);
    }
}

#[test]
fn sibling_branch_order_survives_extra_nested_counter_event() {
    for nested in [false, true] {
        let second = if nested {
            "Eff_AddCounter(Global,C,1)"
        } else {
            "ClearSequence"
        };
        let ini = format!(
            "[Tag:Flag]\n[Tag:Observed]\n\
[Counter:A]\nScope=Global\nMin=0\nMax=1\nInitial=0\n\
[Counter:B]\nScope=Global\nMin=0\nMax=1\nInitial=0\n\
[Counter:C]\nScope=Global\nMin=0\nMax=1\nInitial=0\n\
[Entity:Unit]\nEvents=Start\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Eff_AddCounter(Global,A,1),Eff_AddCounter(Global,B,1),Parent\n\
[Event:First]\nGlobal=yes\nEvent=OnCounterChanged(A)\nEffect=MarkSequence\n\
[Event:Second]\nGlobal=yes\nEvent=OnCounterChanged(B)\nEffect={second}\n\
[Event:Nested]\nGlobal=yes\nEvent=OnCounterChanged(C)\nEffect=ClearSequence\n\
[Event:Done]\nGlobal=yes\nEvent=OnCustomSignal(Done)\nEffect=Eff_SetTag(Global,Observed,true)\n\
[Condition:Cleared]\nOp=Cond_HasTag(Global,Flag,false)\n\
[Effect:Parent]\nSequence=Check\n[Effect:Check]\nOp=Eff_SignalAfterIf(Global,Done,1,Cleared)\n\
[Effect:MarkSequence]\nSequence=Mark\n[Effect:Mark]\nOp=Eff_SetTag(Global,Flag,true)\n\
[Effect:ClearSequence]\nSequence=Clear\n[Effect:Clear]\nOp=Eff_SetTag(Global,Flag,false)\n"
        );
        let c = compile_ini("sibling-causality.ini", &ini).unwrap();
        let unit = c.symbols.template("Unit").unwrap();
        let flag = c.symbols.tag("Flag").unwrap();
        let observed = c.symbols.tag("Observed").unwrap();
        let mut sim = Sim::try_new(c.rules, 1).unwrap();
        sim.step(&[spawn(unit)]).unwrap();
        assert!(!sim.has_tag(ScopeTarget::Global, flag), "nested={nested}");
        sim.step(&[]).unwrap();
        assert!(
            sim.has_tag(ScopeTarget::Global, observed),
            "nested={nested}"
        );
        assert!(sim.diagnostics().is_empty());
    }
}
