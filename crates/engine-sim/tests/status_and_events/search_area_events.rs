// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{EventId, RuleKind, compile_ini};
use engine_sim::{
    Command, DiagnosticKind, HouseId, HouseSetup, Position, RuntimeUnsupported, ScopeTarget, Sim,
};
use std::sync::Arc;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..12)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    )
}
fn houses() -> Vec<HouseSetup> {
    vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 0,
            alliance: 1,
        },
    ]
}
fn spawn(template: engine_schema::TemplateId, house: u32, x: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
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
fn area_uses_prestate_nested_targets_and_survives_event_renaming() {
    let ini = "[Tag:Marked]\n[Counter:Hits]\nScope=Entity\nMin=0\nMax=20\nInitial=0\n\
[Entity:Host]\nVitality.MaxHP=100\nEvents=First,Second\n[Entity:Victim]\nVitality.MaxHP=100\n\
[Filter:Enemies]\nAllowRelation=Enemy\n[SearchArea:Outer]\nRadius=4\nMaxTargets=3\nTargetFilter=Enemies\n\
[SearchArea:Inner]\nRadius=0\nMaxTargets=1\n[Event:First]\nEvent=OnSpawn\nEffect=Search,Mark\n\
[Event:Second]\nEvent=OnSpawn\nEffect=Clear\n[Effect:Search]\nOp=Eff_SearchArea(Self,Outer,Nested)\n\
[Effect:Nested]\nOp=Eff_SearchArea(Target,Inner,Leaf)\n[Effect:Leaf]\nOp=Eff_AddCounter(Target,Hits,1)\n\
[Effect:Mark]\nOp=Eff_SearchArea(Self,Outer,Set)\n[Effect:Clear]\nOp=Eff_SearchArea(Self,Outer,Unset)\n\
[Effect:Set]\nOp=Eff_SetTag(Target,Marked,true)\n[Effect:Unset]\nOp=Eff_SetTag(Target,Marked,false)\n";
    for input in [
        ini.to_owned(),
        ini.replace("First", "Zulu").replace("Second", "Alpha"),
    ] {
        let c = compile_ini("area.ini", &input).unwrap();
        let host = c.symbols.template("Host").unwrap();
        let victim = c.symbols.template("Victim").unwrap();
        let hits = c.symbols.counter("Hits").unwrap();
        let marked = c.symbols.tag("Marked").unwrap();
        let mut sim = Sim::try_new_on_map(c.rules, houses(), map()).unwrap();
        sim.step(&[
            spawn(host, 0, 0),
            spawn(victim, 1, 1),
            spawn(victim, 1, 3),
            spawn(victim, 0, 2),
            spawn(victim, 1, 7),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        for &id in &ids[1..3] {
            assert_eq!(sim.counter(ScopeTarget::Entity(id), hits), Some(1));
            assert!(!sim.has_tag(ScopeTarget::Entity(id), marked));
        }
        for &id in [&ids[0], &ids[3], &ids[4]] {
            assert_eq!(sim.counter(ScopeTarget::Entity(id), hits), Some(0));
        }
        assert!(sim.diagnostics().is_empty());
    }
}

#[test]
fn sequence_stage_may_search_but_area_child_may_not_be_sequence() {
    let base = "[Tag:Marked]\n[Entity:Host]\nVitality.MaxHP=100\nEvents=Start\n[SearchArea:A]\nRadius=0\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Main\n[Effect:Main]\nSequence=Stage\n\
[Effect:Stage]\nOp=Eff_SearchArea(Self,A,Child)\n[Effect:Child]\nOp=Eff_SetTag(Target,Marked,true)\n";
    let c = compile_ini("sequence-area.ini", base).unwrap();
    let host = c.symbols.template("Host").unwrap();
    let marked = c.symbols.tag("Marked").unwrap();
    let mut sim = Sim::try_new_on_map(c.rules, houses(), map()).unwrap();
    sim.step(&[spawn(host, 0, 0)]).unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(sim.entities().next().unwrap()), marked));
    let rejected = base.replace(
        "[Effect:Child]\nOp=Eff_SetTag(Target,Marked,true)",
        "[Effect:Child]\nSequence=Leaf\n[Effect:Leaf]\nOp=Eff_SetTag(Target,Marked,true)",
    );
    let c = compile_ini("nested-sequence.ini", &rejected).unwrap();
    let expected = RuntimeUnsupported::Event(event_id(&c, "Start"));
    let error = Sim::try_new_on_map(c.rules, houses(), map()).err().unwrap();
    assert!(error.unsupported_operations.contains(&expected));
    let c = compile_ini("no-map.ini", base).unwrap();
    let expected = RuntimeUnsupported::Event(event_id(&c, "Start"));
    assert!(
        Sim::try_new(c.rules, 2)
            .err()
            .unwrap()
            .unsupported_operations
            .contains(&expected)
    );
}

#[test]
fn area_exhaustion_rejects_the_whole_bucket_and_resets_each_frame() {
    let tags = vec!["Candidate"; 9000].join(",");
    let ini = format!(
        "[Tag:Candidate]\n[Tag:Other]\n[Entity:Host]\nVitality.MaxHP=100\nEvents=Pulse\n\
[Entity:Victim]\nVitality.MaxHP=100\nTags=Candidate\n[Filter:F]\nRequireTags={tags}\n\
[SearchArea:A]\nRadius=10\nMaxTargets=8\nTargetFilter=F\n[Event:Pulse]\nEvent=OnPeriodicTick(1)\n\
Effect=Eff_SetTag(Self,Other,true),Search\n[Effect:Search]\nOp=Eff_SearchArea(Self,A,Mark)\n\
[Effect:Mark]\nOp=Eff_SetTag(Target,Other,true)\n"
    );
    let c = compile_ini("area-budget.ini", &ini).unwrap();
    let host = c.symbols.template("Host").unwrap();
    let victim = c.symbols.template("Victim").unwrap();
    let other = c.symbols.tag("Other").unwrap();
    let mut sim = Sim::try_new_on_map(c.rules, houses(), map()).unwrap();
    let mut commands = vec![spawn(host, 0, 0)];
    commands.extend((1..=8).map(|x| spawn(victim, 1, x)));
    sim.step(&commands).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    for _ in 0..2 {
        sim.step(&[]).unwrap();
        assert!(
            sim.diagnostics()
                .iter()
                .any(|d| d.kind == DiagnosticKind::AreaWorkLimit)
        );
        assert!(
            ids.iter()
                .all(|&id| !sim.has_tag(ScopeTarget::Entity(id), other))
        );
    }
}

#[test]
fn tagged_search_destroys_non_vitality_entities_and_does_not_reuse_stale_membership() {
    let ini = "[Tag:Candidate]\n[Entity:Host]\nVitality.MaxHP=100\nEvents=Pulse\n\
[Entity:Tagged]\nTags=Candidate\n[Entity:Plain]\n\
[SearchArea:A]\nRadius=4\nMaxTargets=8\nIndexTag=Candidate\n\
[Event:Pulse]\nEvent=OnPeriodicTick(1)\nEffect=Search\n\
[Effect:Search]\nOp=Eff_SearchArea(Self,A,Destroy)\n\
[Effect:Destroy]\nOp=Eff_DestroyEntity(Target)\n";
    let c = compile_ini("area-destroy.ini", ini).unwrap();
    let host = c.symbols.template("Host").unwrap();
    let tagged = c.symbols.template("Tagged").unwrap();
    let plain = c.symbols.template("Plain").unwrap();
    let mut sim = Sim::try_new_on_map(c.rules, houses(), map()).unwrap();
    sim.step(&[spawn(host, 0, 0), spawn(tagged, 1, 1)]).unwrap();
    let initial: Vec<_> = sim.entities().collect();
    sim.step(&[]).unwrap();
    assert_eq!(sim.entities().collect::<Vec<_>>(), vec![initial[0]]);
    sim.step(&[spawn(plain, 1, 1)]).unwrap();
    let replacement: Vec<_> = sim.entities().collect();
    assert_eq!(replacement.len(), 2);
    assert_ne!(replacement[1], initial[1]);
    sim.step(&[spawn(tagged, 1, 2)]).unwrap();
    assert_eq!(sim.entities().collect::<Vec<_>>(), replacement);
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn search_preserves_source_and_self_while_rebinding_target() {
    let ini = "[Tag:SourceMark]\n[Tag:SelfMark]\n[Tag:TargetMark]\n\
[Entity:Shooter]\nVitality.MaxHP=100\nAbilities=Fire\n\
[Entity:Victim]\nVitality.MaxHP=100\nEvents=Hurt\n\
[SearchArea:GunAcquisition]\nRadius=8\n[Ability:Fire]\nSearchArea=GunAcquisition\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_DealDamage(Target,1)\n\
[Filter:Enemy]\nAllowRelation=Enemy\n[SearchArea:A]\nRadius=4\nMaxTargets=1\nTargetFilter=Enemy\n\
[Event:Hurt]\nEvent=OnPostTakeDamage\nEffect=Source,Subject,Selected\n\
[Effect:Source]\nOp=Eff_SearchArea(Self,A,MarkSource)\n[Effect:Subject]\nOp=Eff_SearchArea(Self,A,MarkSelf)\n\
[Effect:Selected]\nOp=Eff_SearchArea(Self,A,MarkTarget)\n\
[Effect:MarkSource]\nOp=Eff_SetTag(Source,SourceMark,true)\n\
[Effect:MarkSelf]\nOp=Eff_SetTag(Self,SelfMark,true)\n\
[Effect:MarkTarget]\nOp=Eff_SetTag(Target,TargetMark,true)\n";
    let c = compile_ini("area-roles.ini", ini).unwrap();
    let shooter = c.symbols.template("Shooter").unwrap();
    let victim = c.symbols.template("Victim").unwrap();
    let source_mark = c.symbols.tag("SourceMark").unwrap();
    let self_mark = c.symbols.tag("SelfMark").unwrap();
    let target_mark = c.symbols.tag("TargetMark").unwrap();
    let mut sim = Sim::try_new_on_map(c.rules, houses(), map()).unwrap();
    sim.step(&[spawn(shooter, 0, 0), spawn(victim, 1, 2)])
        .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert!(sim.has_tag(ScopeTarget::Entity(ids[0]), source_mark));
    assert!(sim.has_tag(ScopeTarget::Entity(ids[1]), self_mark));
    assert!(sim.has_tag(ScopeTarget::Entity(ids[0]), target_mark));
    assert!(!sim.has_tag(ScopeTarget::Entity(ids[1]), target_mark));
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn nested_area_references_respect_depth_and_staged_damage_hooks() {
    fn graph(count: usize) -> String {
        let mut ini = String::from(
            "[Tag:T]\n[Entity:Host]\nVitality.MaxHP=100\nEvents=Start\n[SearchArea:A]\nRadius=0\n[Event:Start]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,A,E0000)\n",
        );
        for i in 0..count {
            let op = if i + 1 == count {
                "Eff_SetTag(Target,T,true)".to_owned()
            } else {
                format!("E{:04}", i + 1)
            };
            ini.push_str(&format!("[Effect:E{i:04}]\nOp={op}\n"));
        }
        ini
    }
    let accepted = compile_ini("area-depth-ok.ini", &graph(4095)).unwrap();
    assert!(Sim::try_new_on_map(accepted.rules, houses(), map()).is_ok());
    let rejected = compile_ini("area-depth-long.ini", &graph(4096)).unwrap();
    let expected = RuntimeUnsupported::Event(event_id(&rejected, "Start"));
    assert!(
        Sim::try_new_on_map(rejected.rules, houses(), map())
            .err()
            .unwrap()
            .unsupported_operations
            .contains(&expected)
    );
    for (event, op) in [
        ("OnPreFatalDamage", "Eff_PreventDeath()"),
        ("OnPreTakeDamage", "Eff_SetDamage(0)"),
    ] {
        let ini = format!(
            "[Counter:Shield]\nScope=Entity\nMin=0\nMax=10\nInitial=10\n[Entity:Host]\nVitality.MaxHP=100\nEvents=Hook\n[SearchArea:A]\nRadius=0\n[Event:Hook]\nEvent={event}\nEffect=Sequence\n[Effect:Sequence]\nSequence=Stage\n[Effect:Stage]\nOp=Eff_SearchArea(Self,A,Leaf)\n[Effect:Leaf]\nOp={op}\n"
        );
        let c = compile_ini("area-staged-hook.ini", &ini).unwrap();
        let expected = RuntimeUnsupported::Event(event_id(&c, "Hook"));
        assert!(
            Sim::try_new_on_map(c.rules, houses(), map())
                .err()
                .unwrap()
                .unsupported_operations
                .contains(&expected)
        );
    }
}

#[test]
fn sets_inside_search_and_sequence_share_a_single_prestate() {
    let ini = "[Tag:T]\n[Counter:C]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Entity:Host]\nVitality.MaxHP=100\nEvents=Start\n[SearchArea:A]\nRadius=0\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Main\n[Effect:Main]\nSequence=Stage\n\
[Effect:Stage]\nSet=Search,Other\n[Effect:Search]\nOp=Eff_SearchArea(Self,A,Bundle)\n\
[Effect:Other]\nOp=Eff_AddCounter(Self,C,1)\n[Effect:Bundle]\nSet=Add,Mark,Clear\n\
[Effect:Add]\nOp=Eff_AddCounter(Target,C,2)\n[Effect:Mark]\nOp=Eff_SetTag(Target,T,true)\n\
[Effect:Clear]\nOp=Eff_SetTag(Target,T,false)\n";
    let c = compile_ini("area-set.ini", ini).unwrap();
    let host = c.symbols.template("Host").unwrap();
    let counter = c.symbols.counter("C").unwrap();
    let tag = c.symbols.tag("T").unwrap();
    let mut sim = Sim::try_new_on_map(c.rules, houses(), map()).unwrap();
    sim.step(&[spawn(host, 0, 0)]).unwrap();
    let target = ScopeTarget::Entity(sim.entities().next().unwrap());
    assert_eq!(sim.counter(target, counter), Some(3));
    assert!(!sim.has_tag(target, tag));
    assert!(sim.diagnostics().is_empty());
    let bad = ini.replace(
        "[Effect:Bundle]\nSet=Add,Mark,Clear",
        "[Effect:Bundle]\nSet=Nested\n[Effect:Nested]\nSequence=Add,Mark",
    );
    let c = compile_ini("area-set-sequence.ini", &bad).unwrap();
    let expected = RuntimeUnsupported::Event(event_id(&c, "Start"));
    assert!(
        Sim::try_new_on_map(c.rules, houses(), map())
            .err()
            .unwrap()
            .unsupported_operations
            .contains(&expected)
    );
}

#[test]
fn area_budget_failure_and_later_independent_root_ignore_event_names() {
    // Prime named work until six units remain. The cheap search consumes four;
    // the later probe needs three. The expensive search must exhaust area work
    // only after the cheap search, independent of which event sorts first.
    let tags = vec!["Candidate"; 9000].join(",");
    let mut chain = String::new();
    for i in 0..4096 {
        let op = if i == 4095 {
            "Eff_SetTag(Global,Primed,true)".to_owned()
        } else {
            format!("E{:04}", i + 1)
        };
        chain.push_str(&format!("[Effect:E{i:04}]\nOp={op}\n"));
    }
    let mut priming = vec!["E0000"; 15];
    priming.push("E0006");
    for (cheap_event, expensive_event) in [("Alpha", "Zulu"), ("Zulu", "Alpha")] {
        let ini = format!(
            "[Tag:Candidate]\n[Tag:Primed]\n[Tag:ProbeTag]\n[Tag:RolledBack]\n\
[Entity:Prime]\nEvents=PrimeEvent\n[Entity:Host]\nVitality.MaxHP=100\nEvents={cheap_event},{expensive_event}\n\
[Entity:Probe]\nEvents=ProbeEvent\n[Entity:Victim]\nVitality.MaxHP=100\nTags=Candidate\n\
[Filter:F]\nRequireTags={tags}\n[SearchArea:A_Cheap]\nRadius=0\n\
[SearchArea:B_Expensive]\nRadius=10\nMaxTargets=8\nTargetFilter=F\n\
[Event:PrimeEvent]\nEvent=OnSpawn\nEffect={}\n\
[Event:{cheap_event}]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,A_Cheap,Short0)\n\
[Event:{expensive_event}]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,B_Expensive,Short0)\n\
[Event:ProbeEvent]\nEvent=OnSpawn\nEffect=Probe0\n\
[Effect:Short0]\nOp=Short1\n[Effect:Short1]\nOp=Short2\n[Effect:Short2]\nOp=Eff_SetTag(Self,RolledBack,true)\n\
[Effect:Probe0]\nOp=Probe1\n[Effect:Probe1]\nOp=Probe2\n[Effect:Probe2]\nOp=Eff_SetTag(Self,ProbeTag,true)\n{chain}",
            priming.join(",")
        );
        let c = compile_ini("area-rename-budget.ini", &ini).unwrap();
        let prime = c.symbols.template("Prime").unwrap();
        let host = c.symbols.template("Host").unwrap();
        let probe = c.symbols.template("Probe").unwrap();
        let victim = c.symbols.template("Victim").unwrap();
        let primed = c.symbols.tag("Primed").unwrap();
        let probe_tag = c.symbols.tag("ProbeTag").unwrap();
        let rolled_back = c.symbols.tag("RolledBack").unwrap();
        let probe_event = event_id(&c, "ProbeEvent");
        let mut sim = Sim::try_new_on_map(c.rules, houses(), map()).unwrap();
        let mut commands = vec![spawn(prime, 0, 10), spawn(host, 0, 0), spawn(probe, 0, 9)];
        commands.extend((1..=8).map(|x| spawn(victim, 1, x)));
        sim.step(&commands).unwrap();
        let ids: Vec<_> = sim.entities().collect();
        assert!(sim.has_tag(ScopeTarget::Global, primed));
        assert!(!sim.has_tag(ScopeTarget::Entity(ids[1]), rolled_back));
        assert!(!sim.has_tag(ScopeTarget::Entity(ids[2]), probe_tag));
        assert!(
            sim.diagnostics()
                .iter()
                .any(|d| d.kind == DiagnosticKind::AreaWorkLimit)
        );
        assert!(
            sim.diagnostics()
                .iter()
                .any(|d| d.rule == probe_event && d.kind == DiagnosticKind::EffectWorkLimit)
        );
    }
}

#[test]
fn failed_nested_area_rolls_back_leaf_writes_regardless_of_set_order() {
    let tags = vec!["Candidate"; 9000].join(",");
    let mut children = vec!["ADamage"; 1000];
    children.push("ZFail");
    for reverse in [false, true] {
        if reverse {
            children.reverse();
        }
        let ini = format!(
            "[Tag:Candidate]\n[Tag:Passed]\n\
[Entity:Host]\nVitality.MaxHP=100000\nEvents=HostEvent\n[Entity:Probe]\nVitality.MaxHP=100\nEvents=ProbeEvent\n\
[Entity:Victim]\nVitality.MaxHP=100000\nTags=Candidate\n\
[Filter:F]\nRequireTags={tags}\n[SearchArea:A]\nRadius=0\n\
[SearchArea:B]\nRadius=10\nMaxTargets=8\nTargetFilter=F\n\
[Event:HostEvent]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,A,Bundle)\n\
[Event:ProbeEvent]\nEvent=OnSpawn\nEffect=Eff_SetTag(Self,Passed,true),Eff_DealDamage(Self,1)\n\
[Effect:Bundle]\nSet={}\n[Effect:ADamage]\nOp=Eff_DealDamage(Self,1)\n\
[Effect:ZFail]\nOp=Eff_SearchArea(Self,B,ADamage)\n",
            children.join(",")
        );
        let c = compile_ini("area-set-budget.ini", &ini).unwrap();
        let host = c.symbols.template("Host").unwrap();
        let probe = c.symbols.template("Probe").unwrap();
        let victim = c.symbols.template("Victim").unwrap();
        let passed = c.symbols.tag("Passed").unwrap();
        let mut sim = Sim::try_new_on_map(c.rules, houses(), map()).unwrap();
        let mut commands = vec![spawn(host, 0, 0), spawn(probe, 0, 9)];
        commands.extend((1..=8).map(|x| spawn(victim, 1, x)));
        sim.step(&commands).unwrap();
        let host = sim.entities().next().unwrap();
        let probe = sim.entities().nth(1).unwrap();
        assert!(
            sim.diagnostics()
                .iter()
                .any(|d| d.kind == DiagnosticKind::AreaWorkLimit)
        );
        assert_eq!(
            sim.health(host),
            Some((100000, 100000)),
            "reverse={reverse}"
        );
        assert_eq!(sim.health(probe), Some((99, 100)), "reverse={reverse}");
        assert!(
            sim.has_tag(ScopeTarget::Entity(probe), passed),
            "reverse={reverse}"
        );
    }
}

#[test]
fn leases_on_stationary_receivers_expire_by_source_without_status_stacks() {
    use engine_schema::ModifierKind::MoveSpeed;
    let ini = "
[Entity:Emitter]
Vitality.MaxHP=20
Events=Start,Expire
[Entity:Receiver]
Vitality.MaxHP=20
[Filter:Enemies]
AllowRelation=Enemy
[SearchArea:Nearby]
Radius=5
TargetFilter=Enemies
[Event:Start]
Event=OnSpawn
Effect=Eff_SearchArea(Self,Nearby,Slow),Eff_SignalAfter(Self,Expire,4)
[Effect:Slow]
Op=Eff_SetModifier(Target,Self,MoveSpeed,0.5)
[Event:Expire]
Event=OnCustomSignal(Expire)
Effect=Eff_SearchArea(Self,Nearby,Clear)
[Effect:Clear]
Op=Eff_RemoveModifier(Target,Self,MoveSpeed)
";
    let c = compile_ini("sources.ini", ini).unwrap();
    let emitter = c.symbols.template("Emitter").unwrap();
    let receiver = c.symbols.template("Receiver").unwrap();
    for despawn in [false, true] {
        let mut sim = Sim::try_new_on_map(c.rules.clone(), houses(), map()).unwrap();
        sim.step(&[spawn(receiver, 1, 2)]).unwrap();
        let id = sim.entities().next().unwrap();
        sim.step(&[spawn(emitter, 0, 1)]).unwrap();
        let first = sim.entities().find(|e| *e != id).unwrap();
        assert_eq!(sim.modifier_factor(id, MoveSpeed), Some(1 << 31));
        sim.step(&[spawn(emitter, 0, 3)]).unwrap();
        assert_eq!(sim.modifier_factor(id, MoveSpeed), Some(1 << 30));
        if despawn {
            sim.step(&[Command::Despawn { entity: first }, spawn(emitter, 0, 11)])
                .unwrap();
            assert_eq!(sim.modifier_factor(id, MoveSpeed), Some(1 << 31));
        }
        while sim.frame() < 6 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.modifier_factor(id, MoveSpeed), Some(1 << 31));
        sim.step(&[]).unwrap();
        assert_eq!(sim.modifier_factor(id, MoveSpeed), Some(1 << 32));
    }
}
