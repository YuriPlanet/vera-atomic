// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    ActorSelector as A, ConditionOp as C, CounterComparison, CounterId, DamageOverflow,
    EffectOp as E, EventOp, RuleKind, ValueExprId as V, ValueOp,
};

fn compile(text: &str) -> Result<engine_schema::Compilation, Vec<engine_schema::Diagnostic>> {
    engine_schema::compile_ini("values.ini", text)
}

#[test]
fn compiles_typed_postfix_values_and_damage_operations() {
    let c = compile("[Counter:Shield]\nScope=Entity\nMin=0\nMax=100\nInitial=100\n[Armor:ShieldArmor]\n[Warhead:Hit]\n[ValueExpr:Damage]\nExpr=Clamp(Add(HP(Self),Mul(DamageContext.Raw,-0.5)),Counter(CasterHouse,Shield),Distance(Source,Target))\n[ValueExpr:Zero]\nExpr=0\n[Event:Incoming]\nEvent=OnPreArmorDamage()\nCondition=Cond_ValueGTE(Damage,Zero)\nEffect=Eff_RedirectDamageToCounter(Self,Shield,ShieldArmor,0,0.25,Spill),Eff_SetDamage(Damage),Eff_DealDamageValue(Target,Damage,Hit),Eff_AddCounterValue(CasterHouse,Shield,Zero)\n").unwrap();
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
    assert_eq!(
        event.conditions,
        vec![C::CompareValue {
            left: V(0),
            right: V(1),
            comparison: CounterComparison::GreaterOrEqual
        }]
    );
    assert_eq!(
        event.effects,
        vec![
            E::RedirectDamageToCounter(
                A::Self_,
                CounterId(0),
                engine_schema::ArmorId(0),
                0,
                1_i64 << 30,
                DamageOverflow::Spill
            ),
            E::SetDamage(V(0)),
            E::DealDamageValue(A::Target, V(0), Some(engine_schema::WarheadId(0))),
            E::AddCounterValue(A::CasterHouse, CounterId(0), V(1))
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
        "2147483648",
        "Bogus(1)",
        "1,2",
    ] {
        assert!(compile(&expr(bad)).is_err(), "accepted {bad}");
    }
    assert!(compile("[Event:E]\nEvent=OnSpawn()\nEffect=Eff_SetDamage(Missing)\n").is_err());
}

#[test]
fn remaining_value_primitives_and_signed_extrema_compile() {
    let c = compile("[ValueExpr:Ops]\nExpr=Max(Min(Sub(MaxHP(Target),Absorbed),Div(Final,2)),Add(Raw,-2147483648))\n").unwrap();
    assert_eq!(
        c.rules.value_exprs[0].ops,
        vec![
            ValueOp::MaxHp(A::Target),
            ValueOp::Absorbed,
            ValueOp::Sub,
            ValueOp::Final,
            ValueOp::Constant(2_i64 << 32),
            ValueOp::Div,
            ValueOp::Min,
            ValueOp::Raw,
            ValueOp::Constant(i64::MIN),
            ValueOp::Add,
            ValueOp::Max
        ]
    );
}

#[test]
fn redirect_validates_bounds_and_enum_values() {
    let prefix = "[Armor:A]\n[Counter:C]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n[Event:E]\nEvent=OnPreArmorDamage()\nEffect=";
    for args in [
        "Self,C,A,-1,0,Spill",
        "Self,C,A,0,-0.1,Spill",
        "Self,C,A,0,1.1,Spill",
        "Self,C,A,0,-0.00000000001,Spill",
        "Self,C,A,0,1.00000000001,Spill",
        "Self,C,A,0,1,Other",
        "Self,C,Missing,0,0,Spill",
    ] {
        assert!(
            compile(&format!("{prefix}Eff_RedirectDamageToCounter({args})\n")).is_err(),
            "accepted {args}"
        );
    }
    for args in ["Self,C,A,0,0,Discard", "Self,C,A,1,1,Spill"] {
        assert!(compile(&format!("{prefix}Eff_RedirectDamageToCounter({args})\n")).is_ok());
    }
}
