// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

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
fn armor_inheritance_is_bounded_and_reports_its_ini_section() {
    let mut ini = "[Armor:A000]\n".to_owned();
    for child in 1..=256 {
        ini.push_str(&format!("[Armor:A{child:03}]\nParent=A{:03}\n", child - 1));
    }
    let errors = compile(&ini).unwrap_err();
    assert_eq!(errors.len(), 1);
    assert_eq!(
        (errors[0].source.as_str(), errors[0].section.as_str()),
        ("test.ini", "Armor:A256")
    );
    assert!(errors[0].message.contains("inheritance exceeds 256"));
}

#[test]
fn fixed_values_use_signed_q32_and_checked_input() {
    let result = compile("[Entity:E]\nAppearance.Alpha=0.5\n[DataLink:L]\nOnSourceLost=Keep\nApplyToChild=Eff_SetModifier(Child,Source,WeaponDamage,125%)\n").unwrap();
    assert_eq!(result.rules.entities[0].alpha, Some(1i64 << 31));
    assert_eq!(
        result.rules.data_links[0].apply_to_child,
        vec![EffectOp::SetModifier(
            ActorSelector::Child,
            ActorSelector::Source,
            engine_schema::ModifierKind::WeaponDamage,
            5i64 << 30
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
fn timer_intervals_and_delays_must_be_positive_at_their_ini_location() {
    for (line, field) in [
        (2, "Event=OnPeriodicTick(0)"),
        (3, "Effect=Eff_SignalAfter(Self,E,0)"),
        (3, "Effect=Eff_SignalAfterIf(Self,E,-1,Enabled)"),
    ] {
        let input = if line == 2 {
            format!("[Event:E]\n{field}\n")
        } else {
            format!(
                "[Event:E]\nEvent=OnCustomSignal(E)\n{field}\n[Condition:Enabled]\nOp=Cond_Always()\n"
            )
        };
        let errors = compile(&input).unwrap_err();
        assert!(errors.iter().any(|error| error.source == "test.ini"
            && error.section == "Event:E"
            && error.line == line
            && error.message.contains("must be positive")));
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
    assert!(compile("[Tag:T]\n[Event:E]\nEvent=OnCustomSignal(E)\nEffect=Eff_NotifyHouseEntitiesWithTag(OwnerHouse,T,E)\n").is_err());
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
fn encodes_actor_aware_operations_and_global_event() {
    let c = compile("[Tag:T]\n[Counter:C]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n[Event:R]\nEvent=OnSpawn()\nGlobal=yes\nCondition=Cond_HasTag(Self,T,false),Cond_CounterGTE(OwnerHouse,C,5)\nEffect=Eff_SetTag(OwnerHouse,T,true),Eff_AddCounter(Self,C,-2)\n").unwrap();
    let mut expected = vec![0x56, 0x41, 0, 36];
    expected.extend_from_slice(&1u32.to_le_bytes()); // tag count
    expected.extend_from_slice(&1u32.to_le_bytes()); // counters
    expected.push(0); // Entity scope
    expected.extend_from_slice(&0i64.to_le_bytes());
    expected.extend_from_slice(&10i64.to_le_bytes());
    expected.extend_from_slice(&0i64.to_le_bytes());
    expected.extend_from_slice(&0u32.to_le_bytes()); // entities
    expected.extend_from_slice(&1u32.to_le_bytes()); // events
    expected.push(0); // Spawn
    expected.push(0); // no damage stage order
    expected.extend_from_slice(&2u32.to_le_bytes()); // conditions
    expected.extend_from_slice(&[0, 0]); // HasTag, Self
    expected.extend_from_slice(&0u32.to_le_bytes()); // tag
    expected.push(0); // absent
    expected.extend_from_slice(&[12, 2, 3]); // CompareValue, counter input, OwnerHouse
    expected.extend_from_slice(&0u32.to_le_bytes()); // counter
    expected.push(0); // integer input
    expected.extend_from_slice(&5i64.to_le_bytes());
    expected.push(1); // GreaterOrEqual
    expected.extend_from_slice(&2u32.to_le_bytes()); // effects
    expected.extend_from_slice(&[0, 3]); // SetTag, OwnerHouse
    expected.extend_from_slice(&0u32.to_le_bytes());
    expected.push(1); // present
    expected.extend_from_slice(&[1, 0]); // AddCounter, Self
    expected.extend_from_slice(&0u32.to_le_bytes());
    expected.push(0); // integer input
    expected.extend_from_slice(&(-2i64).to_le_bytes());
    expected.extend_from_slice(&0u32.to_le_bytes()); // templates
    expected.push(1); // global
    expected.extend_from_slice(&[0; 26 * 4]); // remaining tables and elevation model
    expected.extend_from_slice(&1000_u32.to_le_bytes());
    expected.extend_from_slice(&1004_u32.to_le_bytes());
    expected.extend_from_slice(&[1, 0, 0, 0]); // target cost and three policies
    expected.extend_from_slice(&8_u16.to_le_bytes());
    expected.extend_from_slice(&20_u32.to_le_bytes());
    for value in [1_u32, 4, 1000, 60, 8, 4] {
        expected.extend_from_slice(&value.to_le_bytes());
    }
    expected.extend_from_slice(&10_u16.to_le_bytes());
    expected.extend_from_slice(&[0, 1, 2]);
    expected.extend_from_slice(&[0; 8]); // empty surface spans and links
    expected.extend_from_slice(&[0, 0, 1, 0]); // default fog configuration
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

#[test]
fn entity_tag_collision_reports_authored_location_across_layers() {
    let errors = compile_layers(&[
        IniLayer {
            name: "tags.ini",
            text: "[Tag:Unit]\n",
        },
        IniLayer {
            name: "entities.ini",
            text: "[Entity:Unit]\n",
        },
    ])
    .unwrap_err();
    assert!(
        errors.iter().any(|e| e.source == "tags.ini"
            && e.section == "Tag:Unit"
            && e.line == 1
            && e.message.contains("Entity:Unit")
            && e.message.contains("entities.ini:1")),
        "{errors:?}"
    );
    let compiled = compile(
        "[Entity:Unit]\nTags=Unit\n[Event:Ref]\nEvent=OnSpawn\nCondition=Cond_HasTag(Self,Unit)\n",
    )
    .unwrap();
    assert_eq!(
        compiled.rules.entities[0].tags,
        vec![compiled.symbols.tag("Unit").unwrap()]
    );
}

#[test]
fn reports_each_independent_eager_cycle_once() {
    let input = "[Condition:A]\nAll=B,C\n[Condition:B]\nAll=A\n[Condition:C]\nAll=A\n[Condition:D]\nNot=D\n[Effect:E]\nSequence=F\n[Effect:F]\nSequence=E\n[Effect:G]\nSequence=G\n[Effect:H]\nSequence=E\n";
    let errors = compile(input).unwrap_err();
    let cycles: Vec<_> = errors
        .iter()
        .filter(|e| e.message.contains("eager composition cycle"))
        .collect();
    assert_eq!(cycles.len(), 4, "{errors:?}");
    assert_eq!(
        cycles,
        compile(input)
            .unwrap_err()
            .iter()
            .filter(|e| e.message.contains("eager composition cycle"))
            .collect::<Vec<_>>()
    );
    assert!(
        cycles
            .iter()
            .all(|e| e.source == "test.ini" && e.line > 1 && e.message.contains(" -> "))
    );
    assert!(
        cycles
            .iter()
            .any(|e| e.message.contains("Condition:D -> Condition:D"))
    );
    assert!(
        cycles
            .iter()
            .any(|e| e.message.contains("Effect:G -> Effect:G"))
    );
    let overlapping = cycles
        .iter()
        .find(|e| e.message.contains("Condition:A -> Condition:B"))
        .unwrap();
    let (_, references) = overlapping
        .message
        .split_once("Cyclic references: ")
        .unwrap();
    assert_eq!(
        references,
        "Condition:A -> Condition:B, Condition:A -> Condition:C, Condition:B -> Condition:A, Condition:C -> Condition:A"
    );
}

#[test]
fn obsolete_trigger_modes_are_rejected_statically() {
    for mode in ["Passive", "Continuous"] {
        let errors = compile(&format!("[Ability:Legacy]\nTriggerMode={mode}\n")).unwrap_err();
        assert!(errors.iter().any(|error| {
            error.section == "Ability:Legacy" && error.line == 2 && error.message.contains(mode)
        }));
    }
}

#[test]
fn entity_fields_and_components_are_consistent() {
    use engine_schema::Component;
    let removed = compile("[Entity:E]\nCollider.Enabled=no\n").unwrap_err();
    assert!(
        removed
            .iter()
            .any(|e| e.message.contains("unknown key Collider.Enabled"))
    );
    let err = compile("[Entity:E]\nComponents=Transform\nVitality.MaxHP=100\n").unwrap_err();
    assert!(
        err.iter()
            .any(|e| e.line == 3 && e.message.contains("Vitality")),
        "{err:?}"
    );
    let inferred = compile("[Locomotor:L]\nMode=GroundTrack\n[Entity:E]\nVitality.MaxHP=100\nLocomotor=L\nAppearance.Alpha=0.5\n").unwrap();
    assert_eq!(
        inferred.rules.entities[0].components,
        vec![Component::Vitality, Component::Appearance]
    );
    let explicit =
        compile("[Entity:E]\nComponents=Transform,Vitality,CommandQueue\nVitality.MaxHP=100\n")
            .unwrap();
    assert_eq!(
        explicit.rules.entities[0].components,
        vec![
            Component::Transform,
            Component::Vitality,
            Component::CommandQueue
        ]
    );
    let tags_events = compile(
        "[Tag:T]\n[Entity:E]\nComponents=Transform\nTags=T\nEvents=R\n[Event:R]\nEvent=OnSpawn\n",
    )
    .unwrap();
    assert_eq!(
        tags_events.rules.entities[0].components,
        vec![Component::Transform]
    );
}

#[test]
fn ground_track_omitted_speed_remains_one() {
    let default = compile("[Locomotor:L]\nMode=GroundTrack\n").unwrap();
    let explicit = compile("[Locomotor:L]\nMode=GroundTrack\nSpeed=1\n").unwrap();
    assert_eq!(default.rules.locomotors[0].speed, Some(1i64 << 32));
    assert_eq!(default.rules.to_bytes(), explicit.rules.to_bytes());
}

#[test]
fn locomotor_mode_is_derived_only_from_the_definition() {
    use engine_schema::{LocomotorId, LocomotorMode};
    for (mode, value) in [
        ("GroundTrack", LocomotorMode::Ground),
        ("GroundWheel", LocomotorMode::Ground),
        ("Flight", LocomotorMode::Flight),
        ("Ballistic", LocomotorMode::Ballistic),
    ] {
        let input = format!(
            "[Locomotor:L]
Mode={mode}
[Entity:E]
Components=Transform
Locomotor=L
"
        );
        let compiled = compile(&input).unwrap();
        assert_eq!(compiled.rules.entities[0].locomotor, Some(LocomotorId(0)));
        assert_eq!(compiled.rules.locomotors[0].mode, Some(value));
        for flag in ["Locomotor_Track", "Locomotor_Ballistic"] {
            let invalid = input.replace(
                "Components=Transform",
                &format!("Components=Transform,{flag}"),
            );
            assert!(
                compile(&invalid)
                    .unwrap_err()
                    .iter()
                    .any(|error| error.line == 4 && error.message.contains(flag))
            );
        }
    }
}

#[test]
fn generated_tag_collision_reports_preset_invocation() {
    let input = "[Preset:P]\nTemplates=MakeTag\n[PresetSection:MakeTag]\nKind=Tag\nName=${Entity}\n[Entity:E]\n@Preset=P()\n";
    let errors = compile(input).unwrap_err();
    assert!(
        errors.iter().any(|e| e.source == "test.ini"
            && e.line == 7
            && e.message.contains("Tag:E")
            && e.message.contains("Entity:E")),
        "{errors:?}"
    );
}

#[test]
fn field_component_requirements_cover_referenced_lists() {
    use engine_schema::Component;
    let definitions = "[Counter:C]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n[Ability:A]\n[UiBinding:U]\n[WeaponSlot:W]\n";
    let fields = "Weapons.Slots=W\nCounters=C\nAbilities=A\nUiBindings=U\n";
    let inferred = compile(&format!("{definitions}[Entity:E]\n{fields}")).unwrap();
    assert_eq!(
        inferred.rules.entities[0].components,
        vec![
            Component::Weapons,
            Component::Counters,
            Component::Abilities,
            Component::UiBindings
        ]
    );
    let errors = compile(&format!(
        "{definitions}[Entity:E]\nComponents=Transform\n{fields}"
    ))
    .unwrap_err();
    for field in ["Weapons.Slots", "Counters", "Abilities", "UiBindings"] {
        assert!(
            errors.iter().any(|e| e.message.contains(field)),
            "{errors:?}"
        );
    }
}

#[test]
fn weapon_search_radius_is_fixed_and_affects_the_fingerprint() {
    let text = "[SearchArea:A]
Radius=2.5
[WeaponSlot:Gun]
SearchArea=A
";
    let c = compile_ini("range.ini", text).unwrap();
    assert_eq!(
        c.rules.weapon_slots[0].search_area.unwrap().radius,
        5i64 << 31
    );
    let changed = compile_ini("range.ini", &text.replace("2.5", "3")).unwrap();
    assert_ne!(c.rules.fingerprint(), changed.rules.fingerprint());
    assert!(compile_ini("range.ini", &text.replace("2.5", "-0.5")).is_err());
}

#[test]
fn bounded_armor_lookup_shares_factor_and_stops_at_the_step_limit() {
    use engine_schema::WarheadId;
    let c=compile_ini("armor.ini", "[Armor:Root]\n[Armor:Middle]\nParent=Root\n[Armor:Leaf]\nParent=Middle\n[Warhead:Round]\nVerses=Root(50%)\n[Entity:Unit]\nVitality.Armor=Leaf\n").unwrap();
    let armor = c.rules.templates()[c.symbols.template("Unit").unwrap().0 as usize].armor;
    let mut insufficient = 2;
    assert!(
        c.rules
            .armor_factor_bounded(Some(WarheadId(0)), armor, &mut insufficient)
            .is_none()
    );
    assert_eq!(insufficient, 0);
    let mut enough = 3;
    assert_eq!(
        c.rules
            .armor_factor_bounded(Some(WarheadId(0)), armor, &mut enough),
        Some(c.rules.armor_factor(Some(WarheadId(0)), armor))
    );
    assert_eq!(enough, 0);
    assert_eq!(c.rules.armor_factor(Some(WarheadId(0)), armor), 1 << 31);
    assert!(compile("[Armor:A]\n[Warhead:W]\nVerses=A(50%,no,yes,yes)\n").is_err());
}

#[test]
fn source_modifier_has_one_native_syntax() {
    let old = "[DataLink:L]
OnSourceLost=Keep
ApplyToChild=Eff_ModifyWeaponDamage(Child,+25%)
";
    let new = old.replace(
        "Eff_ModifyWeaponDamage(Child,+25%)",
        "Eff_SetModifier(Child,Source,WeaponDamage,1.25)",
    );
    assert!(compile(old).is_err());
    assert!(compile(&new).is_ok());
}
