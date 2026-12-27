// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    ActorSelector::{CasterHouse, OwnerHouse},
    EventOp, ReceiptStage, WatchDependency, WatchDisable, WatchEdge, WatchInitial, WatchQuota,
    WatchScope, WatchUntil, compile_ini,
    vrules::{StripMode, export_runtime_rules, read_runtime_rules},
};

const BASE: &str = "
[Tag:Ready]
[Counter:Signal]
Scope=House
Min=0
Max=99
Initial=0
[Entity:Unit]
[Entity:Plant]
Abilities=Build
[QueueManager:Q]
Capacity=2
ExitOffsets=Offset(1,0)
[Ability:Build]
TriggerMode=Active
QueueManager=Q
ChargeTime=4
ProduceEntity=Unit
[Effect:Request]
Op=Eff_EnqueueAbility(Target,Build)
[Effect:Submit]
Op=Eff_VisitOwned(OwnerHouse,Plant,Request)
[Filter:Public]
RequireTags=Unit
AllowRelation=Enemy
[Condition:Online]
Op=Cond_HasTag(CasterHouse,Ready)
[Condition:Offline]
Not=Online
[Condition:Check]
Any=Online,Offline
[Condition:Budget]
Op=Cond_ValueGTE(Add(Counter(OwnerHouse,Signal),OwnedCount(Plant)),1)
[Condition:Eligible]
All=Check,Budget
";

const QUEUED: &str = "
[Event:Alarm]
Global=yes
Event=OnWatch
Watch.Scope=Identified
Watch.Filter=Public
Watch.Enabled=Online
Watch.Disable=Pause
Watch.Rect=-10,-2,10,2
Watch.Surface=1
Watch.Hold=45
Watch.Initial=Baseline
Watch.House=31
Watch.Limit=1
Watch.Quota=House
Watch.Cooldown=15
Watch.Until=Released
Watch.RetryDelay=3
Watch.Retries=2
Condition=Eligible,Cond_OwnerHasEntityWithTag(Plant)
Effect=Submit

[Event:Credit]
Global=yes
Event=OnReceipt(Alarm,Released)
Effect=Eff_SetTag(Source,Ready,true),Eff_SetTag(Target,Ready,true)
";

fn reject(text: &str, message: &str) {
    let errors = compile_ini("bad.ini", text).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.source == "bad.ini" && e.message.contains(message)),
        "expected {message:?} in {text} but got {errors:?}"
    );
}

#[test]
fn typed_watches_preserve_filters_receipts_and_deduplicate_dependencies() {
    let c = compile_ini("release.ini", &format!("{BASE}{QUEUED}")).unwrap();
    let [watch, receipt] = c.rules.events.as_slice() else {
        panic!()
    };
    let EventOp::Watch(w) = watch.event else {
        panic!()
    };
    assert_eq!(w.scope, WatchScope::Identified);
    assert_eq!(w.house, Some(31));
    assert_eq!(w.surface, Some(1));
    assert_eq!(w.rect, Some([-10, -2, 10, 2]));
    assert!(w.filter.is_some() && w.enabled.is_some());
    assert_eq!(
        (w.edge, w.initial, w.disable),
        (WatchEdge::Rise, WatchInitial::Baseline, WatchDisable::Pause)
    );
    assert_eq!(
        (w.hold, w.limit, w.cooldown, w.retry_delay, w.retries),
        (45, 1, 15, 3, 2)
    );
    assert_eq!(
        (w.quota, w.until),
        (WatchQuota::House, WatchUntil::Released)
    );
    assert!(matches!(receipt.event, EventOp::Receipt(id, ReceiptStage::Released) if id.0 == 0));
    assert_eq!(
        watch.watch_dependencies(&c.rules).unwrap(),
        [
            WatchDependency::Counter(OwnerHouse, c.symbols.counter("Signal").unwrap()),
            WatchDependency::Tag(CasterHouse, c.symbols.tag("Ready").unwrap()),
            WatchDependency::Owned(c.symbols.tag("Plant").unwrap()),
        ]
    );
    assert!(receipt.watch_dependencies(&c.rules).unwrap().is_empty());
    for strip in [StripMode::All, StripMode::Bindings] {
        let bytes = export_runtime_rules(&c, strip).unwrap();
        let decoded = read_runtime_rules(&bytes).unwrap();
        assert_eq!(decoded.rules, c.rules);
    }
}

#[test]
fn declaration_name_does_not_participate_in_dispatch_order() {
    let text = format!("{BASE}{QUEUED}");
    let a = compile_ini("a.ini", &text).unwrap();
    let b = compile_ini("b.ini", &text.replace("Alarm", "Zone")).unwrap();
    let c = compile_ini("c.ini", &text.replace("Watch.Limit=1", "Watch.Limit=2")).unwrap();
    let key = a.rules.events[0].dispatch_key();
    assert_eq!(key, b.rules.events[1].dispatch_key());
    assert_ne!(key, c.rules.events[0].dispatch_key());
}

#[test]
fn invalid_scope_region_edge_and_timing_are_rejected() {
    for (fields, expected) in [
        ("", "Watch.Scope"),
        ("Watch.Scope=Global\nWatch.House=0", "Watch.House"),
        ("Watch.Scope=Visible\nWatch.House=32", "Watch.House"),
        ("Watch.Scope=Entity\nWatch.Quota=House", "House quota"),
        ("Watch.Scope=House\nWatch.Filter=Public", "Watch.Filter"),
        ("Watch.Scope=Global\nWatch.Surface=0", "Watch.Surface"),
        ("Watch.Scope=Entity\nWatch.Rect=1,2,3", "Watch.Rect"),
        ("Watch.Scope=Entity\nWatch.Rect=1,3,7,2", "Watch.Rect"),
        ("Watch.Scope=Entity\nWatch.Hold=0", "Watch.Hold"),
        ("Watch.Scope=Entity\nWatch.Edge=Enter", "rectangle"),
        (
            "Watch.Scope=Visible\nWatch.Surface=0\nWatch.Edge=Leave",
            "Entity",
        ),
        ("Watch.Scope=Entity\nWatch.Edge=Death", "Death"),
        (
            "Watch.Scope=Visible\nWatch.Edge=Death\nWatch.Hold=2",
            "Watch.Hold",
        ),
        (
            "Watch.Scope=Identified\nWatch.Edge=Death\nWatch.Initial=Baseline",
            "Watch.Initial",
        ),
        ("Watch.Scope=House\nWatch.Disable=Pause", "Watch.Enabled"),
        ("Watch.Scope=House\nWatch.RetryDelay=2", "Watch.RetryDelay"),
        (
            "Watch.Scope=House\nWatch.RetryDelay=2\nWatch.Retries=1",
            "tracked request",
        ),
    ] {
        reject(
            &format!("{BASE}[Event:X]\nGlobal=yes\nEvent=OnWatch\n{fields}\n"),
            expected,
        );
    }
    for event in ["OnSpawn", "OnReceipt(X,Released)"] {
        reject(
            &format!("[Event:X]\nEvent={event}\nWatch.Scope=Entity\n"),
            "Watch.Scope",
        );
    }
}

#[test]
fn entity_subscription_uses_only_one_mount_and_can_test_its_own_facts() {
    let data = format!(
        "{BASE}[Entity:Courier]\nEvents=Crossing\n[Event:Crossing]\nEvent=OnWatch\nWatch.Scope=Entity\nWatch.Surface=2\nWatch.Edge=Leave\nCondition=Cond_HasTag(Self,Ready)\nEffect=Eff_SetTag(Self,Ready,false)\n"
    );
    let c = compile_ini("entity.ini", &data).unwrap();
    assert_eq!(
        c.rules.events[0].templates,
        [c.symbols.template("Courier").unwrap()]
    );
    assert_eq!(
        c.rules.events[0].watch_dependencies(&c.rules).unwrap(),
        [WatchDependency::Tag(
            engine_schema::ActorSelector::Self_,
            c.symbols.tag("Ready").unwrap()
        )]
    );
    reject(&(data.clone() + "Global=yes\n"), "subscription");
    reject(&data.replace("Events=Crossing", ""), "subscription");
}

#[test]
fn observation_filters_cannot_read_secrets_but_a_new_selection_can_bind_target() {
    let data = format!(
        "{BASE}[Event:Lost]\nGlobal=yes\nEvent=OnWatch\nWatch.Scope=Visible\nWatch.Edge=Fall\nWatch.Filter=Public\n"
    );
    let nested = "Eff_VisitOwned(CasterHouse,Plant,Mark)";
    let valid = format!(
        "{data}Effect=Eff_RevealArea(TargetCell,1,2),{nested}\n[Effect:Mark]\nOp=Eff_SetTag(Target,Ready,true)\n"
    );
    compile_ini("permitted.ini", &valid).unwrap();
    reject(
        &valid.replace("Effect=Eff_RevealArea", "Effect=Mark,Eff_RevealArea"),
        "unbound",
    );
    reject(
        &valid.replace("RequireTags=Unit", "Condition=Cond_HasTag(Target,Ready)"),
        "Watch.Filter",
    );
    for effect in [
        "Eff_SetTag(Target,Ready,true)",
        "Eff_SetTag(Source,Ready,true)",
        "Eff_SetTag(Self,Ready,true)",
        "Eff_AddCounter(CasterHouse,Signal,HP(Target))",
        "Eff_RevealArea(Source,1,2)",
    ] {
        reject(&format!("{data}Effect={effect}\n"), "unbound");
    }
    for scope in ["Global", "House"] {
        reject(
            &format!(
                "{BASE}[Event:X]\nGlobal=yes\nEvent=OnWatch\nWatch.Scope={scope}\nEffect=Eff_RevealArea(TargetCell,3,2)\n"
            ),
            "unbound",
        );
    }
}

#[test]
fn poll_only_private_and_non_deterministic_predicates_never_compile() {
    let data = format!("{BASE}[Event:X]\nGlobal=yes\nEvent=OnWatch\nWatch.Scope=Identified\n");
    for (predicate, error) in [
        ("Cond_HasTag(Self,Ready)", "actor"),
        ("Cond_HasTag(Target,Ready)", "actor"),
        ("Cond_HasTag(Source,Ready)", "actor"),
        ("Cond_ValueGTE(Counter(Global,Signal),1)", "counter scope"),
        ("Cond_Chance(50)", "deterministic"),
        ("Cond_ValueGT(Draw(10,7),1)", "deterministic"),
        ("Cond_ValueLT(HP(Target),5)", "deterministic"),
        ("Cond_ValueLT(OwnedCount(Plant,Target),5)", "deterministic"),
    ] {
        reject(&format!("{data}Condition={predicate}\n"), error);
        reject(
            &format!(
                "{data}Watch.Enabled=Composite\n[Condition:Composite]\nNot=Nested\n[Condition:Nested]\nOp={predicate}\n"
            ),
            error,
        );
    }
}

#[test]
fn tracked_submission_and_receipt_validate_actual_operation_shape() {
    let text = format!("{BASE}{QUEUED}");
    for (old, new, why) in [
        ("ProduceEntity=Unit", "", "exit product"),
        (
            "ProduceEntity=Unit",
            "ProduceEntity=Unit\nProductPlacement=Target",
            "exit product",
        ),
        (
            "[Entity:Unit]",
            "[Entity:Unit]\nFootprint=Rect(2,2)\nBlueprint=yes",
            "exit product",
        ),
        (
            "Effect=Submit",
            "Effect=Submit,Submit",
            "exactly one enqueue",
        ),
        (
            "Op=Eff_EnqueueAbility(Target,Build)",
            "Op=Eff_EnqueueAbility(Self,Build)",
            "Target",
        ),
        (
            "Effect=Submit",
            "Effect=Eff_EnqueueAbility(OwnerHouse,Build)",
            "subject differ",
        ),
        ("Until=Released", "Until=Committed", "Watch.Until"),
        ("Alarm,Released", "Alarm,Accepted", "unbound"),
        ("Alarm,Released", "Alarm,Invalid", "ReceiptStage"),
        ("Alarm,Released", "Credit,Released", "cycl"),
    ] {
        reject(&text.replace(old, new), why);
    }
    for origin in ["OnSpawn", "OnWatch\nWatch.Scope=Entity"] {
        reject(
            &format!(
                "{BASE}[Event:A]\nEvent={origin}\nGlobal=yes\n[Event:B]\nGlobal=yes\nEvent=OnReceipt(A,Accepted)\n"
            ),
            "OnReceipt",
        );
    }
}

#[test]
fn tracked_requests_require_a_real_trigger_context_not_a_simulated_manual_cast() {
    let direct = "[Event:X]\nEvent=OnWatch\nGlobal=yes\nWatch.Scope=Entity\n\
        Watch.Until=Committed\nEffect=Eff_EnqueueAbility(Self,Use)\n\
        [Entity:Unit]\nAbilities=Use\n[Tag:Ready]\n[Ability:Use]\n\
        TriggerMode=Active\nStartCondition=Cond_HasTag(Self,Ready)\n";
    // Not ready yet is a live condition; a missing input channel is structural.
    compile_ini("future.ini", direct).unwrap();
    reject(&direct.replace("=Active", "=Auto"), "direct enqueue");
    reject(
        &format!("{direct}SearchArea=Aim\n[SearchArea:Aim]\nRadius=3\n"),
        "direct enqueue",
    );
    reject(
        &format!("{direct}CastSteps=Pick\n[CastStep:Pick]\nInput=Entity\n"),
        "CastStep.Input",
    );
    let house = direct.replace("Self,Use", "OwnerHouse,Use");
    reject(&house, "subject differ");
    let house = house
        .replace("Abilities=Use", "")
        .replace("[Ability:Use]", "[Ability:Use]\nSubject=House")
        .replace("Self,Ready", "OwnerHouse,Ready");
    compile_ini("house.ini", &house).unwrap();
    for stage in ["Accepted", "Committed", "Cancelled", "Failed", "Rejected"] {
        let notice = format!(
            "[Event:Notice]\nGlobal=yes\nEvent=OnReceipt(X,{stage})\nEffect=Mark\n[Effect:Mark]\nOp=Eff_SetTag(Source,Ready,true)\n"
        );
        reject(&format!("{house}{notice}"), "unbound");
        let entity = format!("{direct}{notice}");
        if stage == "Rejected" {
            reject(&entity, "unbound");
        } else {
            compile_ini("optional-executor.ini", &entity).unwrap();
        }
        let owned = notice.replace("Op=Eff_SetTag(Source,", "Op=Eff_SetTag(OwnerHouse,");
        compile_ini("beneficiary.ini", &format!("{house}{owned}")).unwrap();
    }
    reject(
        &house.replace("OwnerHouse,Use", "Self,Use"),
        "subject differ",
    );

    let queue = format!("{BASE}{QUEUED}[SearchArea:Aim]\nRadius=3\n");
    let weapon = queue.replace("QueueManager=Q", "QueueManager=Q\nSearchArea=Aim");
    reject(&weapon, "automatically resolved target");
    for queue in [queue, weapon] {
        let manual = queue.replace("QueueManager=Q", "QueueManager=Q\nCastSteps=Pick");
        let manual = format!("{manual}[CastStep:Pick]\nInput=Entity\n");
        reject(&manual, "CastStep.Input");
        let automatic = format!("{manual}AutoSearchArea=Aim\n");
        compile_ini("queued.ini", &automatic).unwrap();
        let second = automatic.replace("CastSteps=Pick", "CastSteps=Pick,Again");
        reject(
            &format!("{second}[CastStep:Again]\nInput=Cell\n"),
            "CastStep.Input",
        );
    }
}

#[test]
fn tracked_request_cannot_invent_a_service_vacancy() {
    let service = "Service.Offset=Offset3(0,0,0)\nService.Period=2\nService.ClientTag=Unit\n\
        Service.Pulse=Reload\nService.Resource=Ammo\nService.VacancyDelay=15\n";
    let queue = BASE
        .replace("Capacity=2\n", &format!("Capacity=2\n{service}"))
        .replace("TriggerMode=Active", "TriggerMode=Vacancy")
        .replace("ChargeTime=4", "");
    let queue = format!(
        "{queue}[Counter:Ammo]\nScope=Entity\nMin=0\nMax=1\nInitial=1\n\
        [Event:Reload]\nEvent=OnCustomSignal(Reload)\n"
    );
    compile_ini("slot.ini", &queue).unwrap();
    reject(&format!("{queue}{QUEUED}"), "service vacancy");
}

#[test]
fn instantaneous_occurrences_do_not_pause_or_replay_later() {
    for scope in [
        "Watch.Scope=Entity\nWatch.Surface=0\nWatch.Edge=Enter",
        "Watch.Scope=Entity\nWatch.Surface=0\nWatch.Edge=Leave",
        "Watch.Scope=Identified\nWatch.Edge=Death",
    ] {
        let data = format!(
            "{BASE}[Event:X]\nGlobal=yes\nEvent=OnWatch\n{scope}\nWatch.Until=Released\nWatch.Enabled=Online\nEffect=Submit\n"
        );
        compile_ini("immediate.ini", &data).unwrap();
        for bad in [
            "Watch.Disable=Pause\n",
            "Watch.RetryDelay=3\nWatch.Retries=1\n",
        ] {
            let text = format!("{data}{bad}");
            let errors = compile_ini("immediate.ini", &text).unwrap_err();
            assert!(errors.iter().any(|e| e.line == text.lines().count() && e.message.contains("sustained edge")), "{errors:?}");
        }
    }
}

#[test]
fn indirect_placement_anchors_respect_the_same_actor_bindings() {
    let data = format!(
        "{BASE}[CellPlacement:Patch]\nTemplate=Unit\nHouse=OwnerHouse\nLandTypes=Clear\nCountTag=Unit\nMaxExisting=20\nMaxCandidates=8\nSeed=5\nOrder=NearTarget\n\
        [Effect:Grant]\nOp=Eff_PlaceEntity(Patch)\n\
        [Event:Report]\nEvent=OnWatch\nGlobal=yes\nWatch.Scope=Visible\nEffect=Eff_VisitOwned(OwnerHouse,Plant,Grant)\n"
    );
    compile_ini("safe.ini", &data).unwrap();
    let raw = data.replace("Eff_VisitOwned(OwnerHouse,Plant,Grant)", "Grant");
    reject(&raw, "unbound");
    reject(
        &data.replace("Order=NearTarget", "Order=NearSubject"),
        "unbound",
    );
    reject(
        &raw.replace("Visible", "Global")
            .replace("NearTarget", "RowMajor"),
        "unbound",
    );
}
