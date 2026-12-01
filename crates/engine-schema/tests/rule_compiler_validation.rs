use engine_schema::{
    ActorSelector, EffectOp, IniLayer, RuleKind, TagId, compile_ini, compile_layers,
};

fn compile(text: &str) -> Result<engine_schema::RuleCompilation, Vec<engine_schema::Diagnostic>> {
    compile_layers(&[IniLayer {
        name: "test.ini",
        text,
    }])
}

#[test]
fn compatibility_entry_point_uses_the_same_layered_compiler() {
    let input = "[Tag:Ready]\n[Entity:Unit]\nTags=Ready\n[Event:Start]\nEvent=OnSpawn()\nCondition=Cond_HasTag(Self,Ready,true)\nEffect=Eff_SetTag(Self,Ready,false)\n";
    let single = compile_ini("same.ini", input).unwrap();
    let layered = compile_layers(&[IniLayer {
        name: "same.ini",
        text: input,
    }])
    .unwrap();
    assert_eq!(single.rules, layered.rules);
    assert_eq!(single.rules.to_bytes(), layered.rules.to_bytes());
    assert_eq!(
        single.symbols.event_location(engine_schema::EventId(0)),
        layered.symbols.event_location(engine_schema::EventId(0))
    );
}

#[test]
fn fixed_values_use_signed_q32_and_checked_input() {
    let result = compile("[Entity:E]\nAppearance.Alpha=0.5\n[DataLink:L]\nOnSourceLost=Keep\nApplyToChild=Eff_ModifyWeaponDamage(Child,+25%)\n").unwrap();
    assert_eq!(result.rules.entities[0].alpha, Some(1i64 << 31));
    assert_eq!(
        result.rules.data_links[0].apply_to_child,
        vec![EffectOp::ModifyWeaponDamage(
            ActorSelector::Child,
            1i64 << 30
        )]
    );
    assert!(compile("[Entity:E]\nAppearance.Alpha=2147483648\n").is_err());
    assert!(compile("[Entity:E]\nAppearance.Alpha=NaN\n").is_err());
}

#[test]
fn unrelated_operand_kinds_and_invalid_symbols_are_rejected() {
    for text in [
        "[Counter:C]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n[Entity:E]\nTags=C\n",
        "[Entity:E]\nComponents=EntityCounter(C)\n[Counter:C]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n",
        "[Tag:T]\n[Filter:F]\nAllowRelation=Filter_HasTag(T)\n",
        "[Ability:A]\nTriggerMode=Whatever\n",
        "[Event:E]\nEvent=OnPeriodicTick(nope)\n",
        "[UiButton:B]\nOnClickEffect=Eff_EnqueueAbility(OwnerFactory(Missing),A)\n[Ability:A]\n",
    ] {
        assert!(compile(text).is_err(), "unexpectedly accepted {text}");
    }
}

#[test]
fn only_eager_composition_cycles_are_static_errors() {
    let mut text = String::new();
    for i in 0..12000 {
        text.push_str(&format!(
            "[Condition:C{i:05}]\nAll=C{:05}\n",
            (i + 1) % 12000
        ));
    }
    let err = compile(&text).unwrap_err();
    assert!(err.iter().any(|e| e.source == "test.ini"
        && e.section.starts_with("Condition:")
        && e.message.contains("cycle")));
    assert!(compile("[Effect:A]\nSequence=B\n[Effect:B]\nSequence=A\n").is_err());
    assert!(compile("[Tag:T]\n[Event:E]\nEvent=OnCustomSignal(E)\nEffect=Eff_NotifyHouseEntitiesWithTag(OwnerHouse,T,E)\n").is_ok());
}

#[test]
fn entity_name_tag_and_layers_are_deterministic() {
    let bare = compile("[Entity:Bare]\n").unwrap();
    assert_eq!(
        bare.rules.entities[0].tags,
        vec![bare.symbols.tag("Bare").unwrap()]
    );
    let layers = [
        IniLayer {
            name: "base",
            text: "[Entity:E]\nVitality.MaxHP=10\n",
        },
        IniLayer {
            name: "mod",
            text: "[Entity:E]\nVitality.MaxHP=20\n",
        },
    ];
    let a = compile_layers(&layers).unwrap();
    let tag = a
        .symbols
        .iter()
        .find(|s| s.kind == RuleKind::Tag && s.name == "E")
        .unwrap()
        .id;
    assert_eq!(a.rules.entities[0].tags, vec![TagId(tag)]);
    assert_eq!(
        a.rules.to_bytes(),
        compile("[Entity:E]\nVitality.MaxHP=20\n")
            .unwrap()
            .rules
            .to_bytes()
    );
    let errors = compile_layers(&[
        layers[0],
        IniLayer {
            name: "mod",
            text: "[Entity:E]\nVitality.MaxHP=bad\n",
        },
    ])
    .unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.source == "mod" && e.section == "Entity:E" && e.line == 2)
    );
}

#[test]
fn additions_preserve_existing_ids_and_entity_name_tag() {
    let base = "[Tag:Z]\n[Tag:A]\n[Entity:Unit]\nTags=Z\n[Event:B]\nEvent=OnSpawn()\n";
    let richer = base.replace("Tags=Z", "Tags=Z\nComponents=Transform")
        + "[Event:Unrelated]\nEvent=OnSpawn()\n";
    let a = compile(base).unwrap();
    let b = compile(&richer).unwrap();
    assert_eq!(a.symbols.tag("A"), Some(TagId(0)));
    assert_eq!(a.symbols.tag("Unit"), Some(TagId(1)));
    assert_eq!(a.symbols.tag("Z"), Some(TagId(2)));
    assert_eq!(a.symbols.tag("Unit"), b.symbols.tag("Unit"));
    assert_eq!(a.symbols.tag("Z"), b.symbols.tag("Z"));
    assert_eq!(a.symbols.template("Unit"), b.symbols.template("Unit"));
    assert_eq!(a.rules.entities[0].tags, b.rules.entities[0].tags);
    assert_eq!(a.rules.entities[0].tags, vec![TagId(2), TagId(1)]);
    assert_eq!(
        a.symbols
            .event_location(engine_schema::EventId(0))
            .unwrap()
            .section,
        "Event:B"
    );
    assert_eq!(
        b.symbols
            .event_location(engine_schema::EventId(0))
            .unwrap()
            .section,
        "Event:B"
    );
    assert!(!a.rules.events[0].global);
}

#[test]
fn legacy_rule_and_prototype_operations_are_rejected() {
    for input in [
        "[Rule:R]\nEvent=OnSpawn()\n",
        "[Event:R]\nEvent=OnSpawn()\nCondition=CounterAtLeast(C,1)\n",
        "[Event:R]\nEvent=Spawn()\n",
    ] {
        assert!(compile(input).is_err(), "accepted {input}");
    }
}

#[test]
fn v3_encodes_actor_aware_operations_and_global_event() {
    let c = compile("[Tag:T]\n[Counter:C]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n[Event:R]\nEvent=OnSpawn()\nGlobal=yes\nCondition=Cond_HasTag(Self,T,false),Cond_CounterGTE(OwnerHouse,C,5)\nEffect=Eff_SetTag(OwnerHouse,T,true),Eff_AddCounter(Self,C,-2)\n").unwrap();
    let mut expected = vec![0x56, 0x41, 0, 4];
    expected.extend_from_slice(&1u32.to_le_bytes()); // tag count
    expected.extend_from_slice(&1u32.to_le_bytes()); // counters
    expected.push(0); // Entity scope
    expected.extend_from_slice(&0i64.to_le_bytes());
    expected.extend_from_slice(&10i64.to_le_bytes());
    expected.extend_from_slice(&0i64.to_le_bytes());
    expected.extend_from_slice(&0u32.to_le_bytes()); // entities
    expected.extend_from_slice(&1u32.to_le_bytes()); // events
    expected.push(0); // Spawn
    expected.extend_from_slice(&2u32.to_le_bytes()); // conditions
    expected.extend_from_slice(&[0, 0]); // HasTag, Self
    expected.extend_from_slice(&0u32.to_le_bytes()); // tag
    expected.push(0); // absent
    expected.extend_from_slice(&[1, 3]); // CompareCounter, OwnerHouse
    expected.extend_from_slice(&0u32.to_le_bytes()); // counter
    expected.push(1); // GreaterOrEqual
    expected.extend_from_slice(&5i64.to_le_bytes());
    expected.extend_from_slice(&2u32.to_le_bytes()); // effects
    expected.extend_from_slice(&[0, 3]); // SetTag, OwnerHouse
    expected.extend_from_slice(&0u32.to_le_bytes());
    expected.push(1); // present
    expected.extend_from_slice(&[1, 0]); // AddCounter, Self
    expected.extend_from_slice(&0u32.to_le_bytes());
    expected.extend_from_slice(&(-2i64).to_le_bytes());
    expected.extend_from_slice(&0u32.to_le_bytes()); // templates
    expected.push(1); // global
    expected.extend_from_slice(&[0; 13 * 4]); // remaining tables
    assert_eq!(c.rules.to_bytes(), expected);
}
#[test]
fn ground_track_speed_is_bounded_fixed_and_encoded() {
    let compile = |speed: &str| {
        engine_schema::compile_ini(
            "speed.ini",
            &format!("[Locomotor:T]\nMode=GroundTrack\nSpeed={speed}\n"),
        )
    };
    assert_eq!(
        compile("0.5").unwrap().rules.locomotors[0].speed,
        Some(1 << 31)
    );
    assert_eq!(
        compile("1").unwrap().rules.locomotors[0].speed,
        Some(1 << 32)
    );
    assert_ne!(
        compile("0.5").unwrap().rules.fingerprint(),
        compile("1").unwrap().rules.fingerprint()
    );
    for value in ["0", "-0.5", "1.01", "0.000000000000000001"] {
        assert!(compile(value).is_err(), "{value}");
    }
}
