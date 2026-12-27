// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    ActorSelector as A, ConditionOp as C, CounterComparison, CounterId, EffectOp as E, EventOp,
    RuleKind, ValueExprId as V, ValueInput as I, ValueOp,
};

fn compile(text: &str) -> Result<engine_schema::Compilation, Vec<engine_schema::Diagnostic>> {
    engine_schema::compile_ini("values.ini", text)
}

#[test]
fn slant_distance_has_two_entity_selectors_and_a_distinct_opcode() {
    let c = compile("[ValueExpr:Slant]\nExpr=Distance3D(Source,Target)\n").unwrap();
    assert_eq!(
        c.rules.value_exprs[0].ops,
        [ValueOp::Distance3D(A::Source, A::Target)]
    );
    for bad in [
        "TargetGroup,Target",
        "Self,OwnerHouse",
        "AreaCenter,Target",
        "Target",
    ] {
        assert!(compile(&format!("[ValueExpr:Slant]\nExpr=Distance3D({bad})\n")).is_err());
    }
}

#[test]
fn compiles_typed_postfix_values_and_damage_operations() {
    let c = compile("[Counter:Shield]\nScope=Entity\nMin=0\nMax=100\nInitial=100\n[Armor:ShieldArmor]\n[Warhead:Hit]\n[ValueExpr:Damage]\nExpr=Clamp(Add(HP(Self),Mul(DamageContext.Raw,-0.5)),Counter(CasterHouse,Shield),Distance(Source,Target))\n[Event:Incoming]\nEvent=OnPreArmorDamage()\nOrder=-3\nCondition=Cond_ValueGTE(Damage,0)\nEffect=Eff_SetDamage(Floor(Mul(DamageContext.Final,ArmorFactor(ShieldArmor)))),Eff_AddCounter(Self,Shield,-1)\n").unwrap();
    assert_eq!(
        c.rules.value_exprs[0].ops,
        vec![
            ValueOp::Hp(A::Self_),
            ValueOp::Raw,
            ValueOp::Constant(-(1_i64 << 31)),
            ValueOp::Mul,
            ValueOp::Add,
            ValueOp::Counter(A::CasterHouse, CounterId(0)),
            ValueOp::Distance(A::Source, A::Target),
            ValueOp::Clamp
        ]
    );
    let event = &c.rules.events[0];
    assert_eq!(event.event, EventOp::PreArmorDamage);
    assert_eq!(event.order, Some(-3));
    assert_eq!(
        event.conditions,
        vec![C::CompareValue {
            left: I::Expr(V(0)),
            right: I::Integer(0),
            comparison: CounterComparison::GreaterOrEqual
        }]
    );
    assert_eq!(
        event.effects,
        vec![
            E::SetDamage(I::Expr(V(1))),
            E::AddCounter {
                actor: A::Self_,
                counter: CounterId(0),
                delta: I::Integer(-1)
            },
        ]
    );
    assert_eq!(
        c.rules.value_exprs[1].ops,
        [
            ValueOp::Final,
            ValueOp::ArmorFactor(engine_schema::ArmorId(0)),
            ValueOp::Mul,
            ValueOp::Floor
        ]
    );
    assert!(
        c.symbols
            .iter()
            .any(|s| s.kind == RuleKind::ValueExpr && s.name == "Damage" && s.id == 0)
    );
}

#[test]
fn expression_limits_references_and_fixed_range_are_validated() {
    let expr = |s: &str| format!("[ValueExpr:A]\nExpr={s}\n");
    let nested = |n| (0..n).fold("1".to_string(), |a, _| format!("Add({a},1)"));
    assert!(compile(&expr(&nested(15))).is_ok());
    assert!(compile(&expr(&nested(16))).is_err());
    // Balanced tree keeps depth below the limit: 31 + 31 + 1 = 63 operations.
    let tree = |n| (0..n).fold("1".to_string(), |a, _| format!("Add({a},{a})"));
    assert_eq!(
        compile(&expr(&tree(5))).unwrap().rules.value_exprs[0]
            .ops
            .len(),
        63
    );
    assert_eq!(
        compile(&expr(&format!("Clamp({},{},0)", tree(4), tree(4))))
            .unwrap()
            .rules
            .value_exprs[0]
            .ops
            .len(),
        64
    );
    assert!(compile(&expr(&format!("Add({},1)", tree(5)))).is_err());
    for bad in [
        "HP(Missing)",
        "Counter(Self,Missing)",
        "Add(1)",
        "2147483648.0",
        "9223372036854775808",
        "ArmorFactor(Missing)",
        "IfGTE(1,2,3)",
        "Bogus(1)",
        "1,2",
    ] {
        assert!(compile(&expr(bad)).is_err(), "accepted {bad}");
    }
    assert!(compile("[Event:E]\nEvent=OnSpawn()\nEffect=Eff_SetDamage(Missing)\n").is_err());
}

#[test]
fn remaining_value_primitives_and_signed_extrema_compile() {
    let c = compile("[ValueExpr:Ops]\nExpr=Max(Min(Sub(MaxHP(Target),Absorbed),Div(Final,2)),IfGTE(Raw,0,Add(Raw,-9223372036854775808),9223372036854775807))\n").unwrap();
    assert_eq!(
        c.rules.value_exprs[0].ops,
        vec![
            ValueOp::MaxHp(A::Target),
            ValueOp::Absorbed,
            ValueOp::Sub,
            ValueOp::Final,
            ValueOp::Integer(2),
            ValueOp::Div,
            ValueOp::Min,
            ValueOp::Raw,
            ValueOp::Integer(0),
            ValueOp::Raw,
            ValueOp::Integer(i64::MIN),
            ValueOp::Add,
            ValueOp::Integer(i64::MAX),
            ValueOp::IfGte,
            ValueOp::Max
        ]
    );
}

#[test]
fn contents_count_reads_only_entity_selectors() {
    let c = compile("[ValueExpr:Count]\nExpr=ContentsCount(Self)\n").unwrap();
    assert_eq!(
        c.rules.value_exprs[0].ops,
        vec![ValueOp::ContentsCount(A::Self_)]
    );
    for bad in [
        "ContentsCount(OwnerHouse)",
        "ContentsCount(Global)",
        "ContentsCount()",
    ] {
        assert!(
            compile(&format!("[ValueExpr:Bad]\nExpr={bad}\n")).is_err(),
            "accepted {bad}"
        );
    }
}

#[test]
fn damage_order_rejects_other_triggers_and_out_of_range_values() {
    for event in [
        "OnSpawn",
        "OnPostTakeDamage",
        "OnPostDealDamage",
        "OnPeriodicTick(1)",
    ] {
        let invalid = format!(
            "[Event:E]
Event={event}
Order=1
"
        );
        let errors = compile(&invalid).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| error.line == 3 && error.message.contains("synchronous damage")),
            "{errors:?}"
        );
    }
    for order in ["2147483648", "-2147483649"] {
        assert!(
            compile(&format!(
                "[Event:E]
Event=OnPreArmorDamage
Order={order}
"
            ))
            .is_err()
        );
    }
    for event in ["OnPreArmorDamage", "OnPreTakeDamage", "OnPreFatalDamage"] {
        assert!(
            compile(&format!(
                "[Event:E]
Event={event}
Order=1
Effect=Eff_SetDamage(0)
"
            ))
            .is_ok()
        );
    }
}

#[test]
fn damage_value_source_is_optional_and_encoded() {
    let prefix = "[Warhead:W]
[ValueExpr:V]
Expr=1
[Event:E]
Event=OnSpawn
Effect=";
    let absent = compile(&format!(
        "{prefix}Eff_DealDamage(Target,V)
"
    ))
    .unwrap();
    assert_eq!(
        absent.rules.events[0].effects[0],
        E::DealDamage(A::Target, I::Expr(V(0)), None, None)
    );
    let specified = compile(&format!(
        "{prefix}Eff_DealDamage(Target,V,Source=Self)
"
    ))
    .unwrap();
    assert_eq!(
        specified.rules.events[0].effects[0],
        E::DealDamage(A::Target, I::Expr(V(0)), None, Some(A::Self_))
    );
    assert_ne!(absent.rules.to_bytes(), specified.rules.to_bytes());
    let warhead = compile(&format!(
        "{prefix}Eff_DealDamage(Target,V,Warhead=W,Source=Source)
"
    ))
    .unwrap();
    let reversed = compile(&format!(
        "{prefix}Eff_DealDamage(Target,V,Source=Source,Warhead=W)
"
    ))
    .unwrap();
    assert_eq!(warhead.rules, reversed.rules);
    assert_eq!(
        warhead.rules.events[0].effects[0],
        E::DealDamage(
            A::Target,
            I::Expr(V(0)),
            Some(engine_schema::WarheadId(0)),
            Some(A::Source)
        )
    );
    for options in [
        "Warhead=Missing",
        "Source=Missing",
        "Warhead=W,Warhead=W",
        "Source=Self,Source=Target",
        "None,Self",
        "W",
        "Unknown=Target",
    ] {
        assert!(
            compile(&format!(
                "{prefix}Eff_DealDamage(Target,V,{options})
"
            ))
            .is_err(),
            "accepted {options}"
        );
    }
}

#[test]
fn life_steal_binds_source_event_and_heal_while_reflection_sets_source() {
    let c = compile(&format!(
        "{}\n[Entity:Unit]\n@Preset=ReflectDamage(0.5),LifeSteal(0.5)\n",
        include_str!("../fixtures/test-mechanics-presets.ini")
    ))
    .unwrap();
    let event = |name| {
        let id = c
            .symbols
            .iter()
            .find(|symbol| symbol.kind == RuleKind::Event && symbol.name == name)
            .unwrap()
            .id;
        &c.rules.events[id as usize]
    };
    let life = event("Unit_LifeSteal");
    assert_eq!(life.event, EventOp::PostDealDamage);
    assert!(!life.global);
    assert_eq!(life.templates.len(), 1);
    assert!(matches!(life.effects[0], E::Heal(A::Self_, _)));
    assert!(matches!(
        event("Unit_ReflectDamage").effects[0],
        E::DealDamage(A::Source, _, None, Some(A::Self_))
    ));
}
