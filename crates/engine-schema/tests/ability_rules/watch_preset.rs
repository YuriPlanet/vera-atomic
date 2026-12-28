// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    EventOp, IniLayer, compile_layers,
    vrules::{
        compile_preset_library, compile_with_preset_packs, export_preset_pack, read_preset_pack,
    },
};

const LIBRARY: &str = r#"
[Preset:Observe]
HostKinds=Event
Arguments=Frames,Reward
Required=Frames,Reward
Type.Frames=Int
Min.Frames=1
Type.Reward=Name
Templates=Decide,Test,Pay
Bindings=Listen,Each,When,HowLong,Who,Subject,Action
[PresetCompat:Monitor]
Preset=Observe
HostKinds=Event
Map.Frames=Observe.For
Map.Reward=Observe.Reward
[PresetBinding:Listen]
Select=Self
Field=Event
Value=OnWatch
[PresetBinding:Each]
Select=Self
Field=Global
Value=yes
[PresetBinding:When]
Select=Self
Field=Watch.Enabled
Value=SecretTest${Section}
[PresetBinding:HowLong]
Select=Self
Field=Watch.Hold
Value=${Frames}
[PresetBinding:Who]
Select=Self
Field=Watch.Filter
Value=SecretView${Section}
[PresetBinding:Subject]
Select=Self
Field=Watch.Scope
Value=Identified
[PresetBinding:Action]
Select=Self
Field=Effect
Mode=Append
Value=SecretEffect${Section}
[PresetSection:Decide]
Kind=Filter
Name=SecretView${Section}
AllowRelation=Enemy
[PresetSection:Test]
Kind=Condition
Name=SecretTest${Section}
Op=Cond_ValueLT(Counter(OwnerHouse,${Reward}),10)
[PresetSection:Pay]
Kind=Effect
Name=SecretEffect${Section}
Op=Eff_AddCounter(OwnerHouse,${Reward},1)
"#;

const TARGET: &str = "
[Counter:Score]
Scope=House
Min=0
Max=20
Initial=0
[Event:Station]
";

fn layer<'a>(name: &'a str, text: &'a str) -> IniLayer<'a> {
    IniLayer { name, text }
}

#[test]
fn event_presets_bare_bindings_and_anonymous_libraries_produce_the_same_subscription() {
    let library = layer("observe.ini", LIBRARY);
    let bare = format!("{TARGET}Observe.For=5\nObserve.Reward=Score\n");
    let explicit = format!("{TARGET}@Preset=Observe(Frames=12,Reward=Score)\n");
    let manual = format!(
        "{TARGET}Global=yes\nEvent=OnWatch\nWatch.Scope=Identified\nWatch.Filter=Enemy\nWatch.Enabled=Available\nWatch.Hold=12\nEffect=Award\n\
        [Filter:Enemy]\nAllowRelation=Enemy\n\
        [Condition:Available]\nOp=Cond_ValueLT(Counter(OwnerHouse,Score),10)\n\
        [Effect:Award]\nOp=Eff_AddCounter(OwnerHouse,Score,1)\n"
    );
    let input = [
        layer("map.ini", &bare),
        layer("balance.ini", "[Event:Station]\nObserve.For=12\n"),
    ];
    let named = compile_layers(&[library, layer("call.ini", &explicit)]).unwrap();
    let raw = compile_layers(&[layer("native.ini", &manual)]).unwrap();
    let compat = compile_layers(&[library, input[0], input[1]]).unwrap();
    let pack = compile_preset_library(&[library]).unwrap();
    let bytes = export_preset_pack(&pack).unwrap();
    assert!(!bytes.windows(6).any(|b| b == b"Secret"));
    let mounted = compile_with_preset_packs(&[read_preset_pack(&bytes).unwrap()], &input).unwrap();
    for c in [named, compat, mounted] {
        assert_eq!(c.rules.to_bytes(), raw.rules.to_bytes());
        assert_eq!(c.rules.fingerprint(), raw.rules.fingerprint());
    }
}

#[test]
fn event_host_rejects_mixed_calls_and_reserved_names_before_and_after_mounting() {
    let mixed = format!(
        "{TARGET}Observe.For=5\nObserve.Reward=Score\n@Preset=Observe(Frames=8,Reward=Score)\n"
    );
    let input = layer("host.ini", &mixed);
    let src = layer("library.ini", LIBRARY);
    assert!(compile_layers(&[src, input]).is_err());
    let pack = compile_preset_library(&[src]).unwrap();
    assert!(compile_with_preset_packs(&[pack], &[input]).is_err());
    for key in [
        "@Preset",
        "@PublicBinding",
        "Global",
        "Event",
        "Effect",
        "Condition",
        "Order",
        "Watch.Hold",
        "Watch.Other",
    ] {
        let bad = LIBRARY.replace("Observe.For", key);
        let src = layer("reserved.ini", &bad);
        for errors in [
            compile_layers(std::slice::from_ref(&src)).unwrap_err(),
            compile_preset_library(&[src]).unwrap_err(),
        ] {
            assert!(
                errors
                    .iter()
                    .any(|e| e.source == "reserved.ini" && e.message.contains("reserved")),
                "{key}: {errors:?}"
            );
        }
    }
}

#[test]
fn ordered_actions_keep_multiplicity_without_changing_regular_set_bindings() {
    let text = format!(
        "{TARGET}Event=OnSpawn\nGlobal=yes\nEffect=Eff_AddCounter(OwnerHouse,Score,2)\n@Preset=Around()\n\
        [Preset:Around]\nHostKinds=Event\nBindings=Begin,End,Same\n\
        [PresetBinding:Begin]\nSelect=Self\nField=Effect\nValue=Eff_AddCounter(OwnerHouse,Score,1)\nMode=Prepend\n\
        [PresetBinding:End]\nSelect=Self\nField=Effect\nValue=Eff_AddCounter(OwnerHouse,Score,1),Eff_AddCounter(OwnerHouse,Score,1)\nMode=Append\n\
        [PresetBinding:Same]\nSelect=Self\nField=Condition\nValue=Cond_Always,Cond_Always\nMode=Append\n"
    );
    let c = compile_layers(&[layer("around.ini", &text)]).unwrap();
    let e = &c.rules.events[0];
    assert_eq!(e.event, EventOp::Spawn);
    assert_eq!(e.conditions, [engine_schema::ConditionOp::Always]);
    let [before, middle, after, again] = e.effects.as_slice() else {
        panic!("lost actions")
    };
    assert_eq!(before, after);
    assert_eq!(after, again);
    assert_ne!(before, middle);
}

#[test]
fn receipt_private_source_is_renamed_while_its_stage_is_a_literal() {
    let source = r#"
[Tag:Committed]
[Preset:Record]
HostKinds=Event
Templates=Private
Bindings=Reply,Each
[PresetSection:Private]
Kind=Event
Name=Hidden${Section}
Global=yes
Event=OnWatch
Watch.Scope=House
Watch.Until=Committed
Effect=Eff_EnqueueAbility(OwnerHouse,Research)
[PresetBinding:Reply]
Select=Self
Field=Event
Value=OnReceipt(Hidden${Section},Committed)
[PresetBinding:Each]
Select=Self
Field=Global
Value=yes
"#;
    let pack = compile_preset_library(&[layer("track.ini", source)]).unwrap();
    let bytes = export_preset_pack(&pack).unwrap();
    assert!(!bytes.windows(6).any(|b| b == b"Hidden"));
    let rules = layer(
        "map.ini",
        "[Ability:Research]\nTriggerMode=Active\nSubject=House\n[Event:Notify]\n@Preset=Record()\n",
    );
    let c = compile_with_preset_packs(&[read_preset_pack(&bytes).unwrap()], &[rules]).unwrap();
    let [id] = c
        .rules
        .events
        .iter()
        .filter_map(|e| match e.event {
            EventOp::Receipt(id, engine_schema::ReceiptStage::Committed) => Some(id),
            _ => None,
        })
        .collect::<Vec<_>>()[..]
    else {
        panic!()
    };
    assert!(matches!(
        c.rules.events[id.0 as usize].event,
        EventOp::Watch(_)
    ));
}

#[test]
fn observed_filters_hide_private_tags_but_keep_default_scope_literals() {
    let source = r#"
[Tag:Visible]
[Preset:Listen]
HostKinds=Event
Arguments=View
Default.View=Visible
Bindings=ScopeBinding
Templates=Except,Predicate
[PresetBinding:ScopeBinding]
Select=Self
Field=Watch.Scope
Value=${View}
[PresetSection:Except]
Kind=Tag
Name=SecretExcluded${Section}
[PresetSection:Predicate]
Kind=Filter
Name=${Section}
ForbidTags=SecretExcluded${Section}
"#;
    let rules = layer(
        "layer.ini",
        "[Event:Entry]\nGlobal=yes\nEvent=OnWatch\nWatch.Filter=Entry\n@Preset=Listen()\n",
    );
    let input = layer("lib.ini", source);
    let compiled = compile_layers(&[input, rules]).unwrap();
    let pack = compile_preset_library(&[input]).unwrap();
    let bytes = export_preset_pack(&pack).unwrap();
    assert!(!bytes.windows(6).any(|b| b == b"Secret"));
    let mounted =
        compile_with_preset_packs(&[read_preset_pack(&bytes).unwrap()], &[rules]).unwrap();
    for c in [compiled, mounted] {
        let EventOp::Watch(spec) = c.rules.events[0].event else {
            panic!()
        };
        assert_eq!(spec.scope, engine_schema::WatchScope::Visible);
        assert_eq!(
            c.rules.filters[spec.filter.unwrap().0 as usize]
                .forbid_tags
                .len(),
            1
        );
    }
}

#[test]
fn yr_core_watch_combinations_are_inert_until_a_map_mounts_them() {
    use engine_schema::{
        ActorSelector, EffectOp, ReceiptStage, RuleKind, RuleSources, WatchDependency, WatchQuota,
        WatchScope, WatchUntil,
    };
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../engine-client/scenarios/skirmish-pack");
    let source = RuleSources::read(&root.join("yr-core/rules.ini")).unwrap();
    let mut defs = source.layers().collect::<Vec<_>>();
    let idle = compile_layers(&defs).unwrap();
    assert!(idle.rules.events.is_empty());
    let input = layer(
        "watch-presets.ini",
        include_str!("../../../engine-client/scenarios/skirmish-pack/testing/watch-presets.ini"),
    );
    let packed = compile_preset_library(&defs).unwrap();
    let anonymous = read_preset_pack(&export_preset_pack(&packed).unwrap()).unwrap();
    let mounted = compile_with_preset_packs(&[anonymous], &[input]).unwrap();
    defs.push(input);
    let plain = compile_layers(&defs).unwrap();
    assert_eq!(plain.rules.to_bytes(), mounted.rules.to_bytes());

    let index = |name| {
        plain
            .symbols
            .iter()
            .find(|s| s.kind == RuleKind::Event && s.name == name)
            .unwrap_or_else(|| panic!("watch-presets.ini is missing event {name}"))
            .id
    };
    let event = |name| &plain.rules.events[index(name) as usize];
    let watch = |name| {
        let EventOp::Watch(w) = event(name).event else {
            panic!("expected a watch")
        };
        w
    };
    let first = watch("Test_First");
    assert_eq!(
        (first.scope, first.quota, first.limit, first.hold),
        (WatchScope::Visible, WatchQuota::House, 1, 1)
    );
    let post = watch("Test_Post");
    assert_ne!(post.filter, first.filter);
    assert_eq!(
        (post.hold, post.surface, post.rect),
        (45, Some(7), Some([4, 3, 6, 5]))
    );
    let order = watch("Test_Respond");
    assert_eq!(
        (order.scope, order.house, order.until),
        (WatchScope::Identified, Some(1), WatchUntil::Released)
    );
    assert_eq!(
        (order.filter, order.limit, order.retry_delay, order.retries),
        (first.filter, 2, 12, 2)
    );
    let [EffectOp::VisitOwned(ActorSelector::OwnerHouse, factory, submit)] =
        event("Test_Respond").effects[..]
    else {
        panic!("missing factory request")
    };
    assert_eq!(factory, plain.symbols.tag("Test_Depot").unwrap());
    assert_eq!(
        plain.rules.effects[submit.0 as usize].op,
        Some(EffectOp::EnqueueAbility(
            ActorSelector::Target,
            plain.symbols.ability("Ability_Reinforce").unwrap()
        ))
    );
    assert_eq!(
        event("Test_Tally").event,
        EventOp::Receipt(
            engine_schema::EventId(index("Test_Respond")),
            ReceiptStage::Released
        )
    );
    let counter = plain.symbols.counter("Test_Reserves").unwrap();
    assert_eq!(
        event("Test_Tally").effects,
        [EffectOp::AddCounter {
            actor: ActorSelector::OwnerHouse,
            counter,
            delta: engine_schema::ValueInput::Integer(1)
        }]
    );
    assert_eq!(watch("Test_Done").hold, 8);
    assert_eq!(
        event("Test_Done").watch_dependencies(&plain.rules).unwrap(),
        [WatchDependency::Counter(ActorSelector::OwnerHouse, counter)]
    );
}
