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
    let input = "[Tag:Ready]\n[Entity:Unit]\nTags=Ready\n[Rule:Start]\nEvent=Spawn\nConditions=HasTag(Entity,Ready,true)\nEffects=SetTag(Entity,Ready,false)\n";
    let single = compile_ini("same.ini", input).unwrap();
    let layered = compile_layers(&[IniLayer {
        name: "same.ini",
        text: input,
    }])
    .unwrap();
    assert_eq!(single.rules, layered.rules);
    assert_eq!(single.rules.to_bytes(), layered.rules.to_bytes());
    assert_eq!(
        single.symbols.rule_location(engine_schema::RuleId(0)),
        layered.symbols.rule_location(engine_schema::RuleId(0))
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
