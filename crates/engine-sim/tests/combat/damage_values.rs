// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, DiagnosticKind, HouseId, Position, RuleTraceEvent, ScopeTarget, Sim};

fn run_shield(
    factor: &str,
    overflow: &str,
    cap: i64,
    penetration: &str,
) -> (i64, i64, i64, i64, i64) {
    let final_damage = "DamageContext.Final";
    let available = "Sub(Counter(Self,Barrier),10)";
    let armor = "ArmorFactor(Shield)";
    let eligible = format!(
        "Min(IfGTE(0,{cap},{final_damage},{cap}),Sub({final_damage},Floor(Mul({final_damage},{penetration}))))"
    );
    let needed = format!("Floor(Mul({eligible},{armor}))");
    let spent = format!("Min({available},{needed})");
    let removed = if overflow == "Discard" {
        eligible
    } else {
        format!("IfGTE({available},{needed},{eligible},Floor(Div({available},{armor})))")
    };
    let ini = format!(
        r"
[Armor:Body]
[Armor:Shield]
[Warhead:Hit]
Verses=Body(50%),Shield({factor})
[Counter:Barrier]
Scope=Entity
Min=10
Max=100
Initial=40
[Counter:Raw]
Scope=Entity
Min=0
Max=1000
Initial=0
[Counter:Absorbed]
Scope=Entity
Min=0
Max=1000
Initial=0
[Counter:Final]
Scope=Entity
Min=0
Max=1000
Initial=0
[Entity:Unit]
Vitality.MaxHP=100
Vitality.Armor=Body
Events=Hit,Shield,Observe
[Event:Hit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,100,Warhead=Hit)
[Event:Shield]
Event=OnPreArmorDamage
Order=0
Effect=Eff_SetDamage(Sub({final_damage},{removed})),Eff_AddCounter(Self,Barrier,Sub(0,{spent}))
[Event:Observe]
Event=OnPostTakeDamage
Effect=Eff_AddCounter(Self,Raw,DamageContext.Raw),Eff_AddCounter(Self,Absorbed,DamageContext.Absorbed),Eff_AddCounter(Self,Final,DamageContext.Final)
"
    );
    let compiled = compile_ini("shield-values.ini", &ini).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let ids =
        ["Barrier", "Raw", "Absorbed", "Final"].map(|name| compiled.symbols.counter(name).unwrap());
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[Command::Spawn {
        template: unit,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_int(0),
            y: SimFixed::from_int(0),
        },
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    let values = ids.map(|id| sim.counter(ScopeTarget::Entity(entity), id).unwrap());
    (
        sim.health(entity).unwrap().0,
        values[0],
        values[1],
        values[2],
        values[3],
    )
}

#[test]
fn ordered_values_apply_penetration_cap_and_shield_armor_before_body_armor() {
    // 25 raw bypasses; 40 is eligible, 30 shield units at 200% pay for
    // 15 raw. The other 45 raw is above the cap and always passes.
    assert_eq!(
        run_shield("200%", "Spill", 40, "0.25"),
        (58, 10, 100, 15, 42)
    );
    assert_eq!(
        run_shield("200%", "Discard", 40, "0.25"),
        (70, 10, 100, 40, 30)
    );
    // A shield immune to the warhead absorbs its capped segment for free.
    assert_eq!(run_shield("0%", "Spill", 40, "0.25"), (70, 40, 100, 40, 30));
    // A zero cap is unlimited; 50% response consumes 30 to absorb 60 raw.
    assert_eq!(run_shield("50%", "Spill", 0, "0"), (80, 10, 100, 60, 20));
}

#[test]
fn incompatible_synchronous_writes_discard_the_entire_bucket_without_rule_priority() {
    for (first, second) in [("A", "Z"), ("Z", "A")] {
        let ini = format!(
            r"
[Counter:Marker]
Scope=Entity
Min=0
Max=10
Initial=0
[ValueExpr:Small]
Expr=5
[ValueExpr:Large]
Expr=8
[Entity:Unit]
Vitality.MaxHP=100
Events=Hit,Earlier,{first},{second}
[Event:Hit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,20)
[Event:Earlier]
Event=OnPreArmorDamage
Order=-5
Effect=Eff_SetDamage(15),Eff_AddCounter(Self,Marker,2)
[Event:{first}]
Event=OnPreArmorDamage
Order=0
Effect=Eff_SetDamage(Small),Eff_AddCounter(Self,Marker,1)
[Event:{second}]
Event=OnPreArmorDamage
Order=0
Effect=Eff_SetDamage(Large)
"
        );
        let compiled = compile_ini("conflicting-damage.ini", &ini).unwrap();
        let unit = compiled.symbols.template("Unit").unwrap();
        let marker = compiled.symbols.counter("Marker").unwrap();
        let mut sim = Sim::new(compiled.rules, 1);
        sim.set_rule_trace_enabled(true);
        sim.step(&[Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_int(0),
                y: SimFixed::from_int(0),
            },
        }])
        .unwrap();
        let entity = sim.entities().next().unwrap();
        assert_eq!(sim.health(entity), Some((80, 100)));
        assert_eq!(sim.counter(ScopeTarget::Entity(entity), marker), Some(0));
        assert_eq!(
            sim.diagnostics()[0].kind,
            DiagnosticKind::ConflictingDamageWrites
        );
        let mut trace = sim.rule_trace().iter();
        let staged = trace
            .find(|record| {
                matches!(
                    record.event,
                    RuleTraceEvent::DamageStage {
                        order: -5,
                        before: 20,
                        after: 15,
                        absorbed: 5,
                    }
                )
            })
            .unwrap();
        assert!(staged.context.bucket.is_some());
        assert!(
            trace.any(|record| record.context.bucket == staged.context.bucket
                && record.event == RuleTraceEvent::DamageRollback)
        );
    }
}

#[test]
fn pre_armor_damage_taken_change_applies_to_the_current_hit() {
    let ini = r"
[Counter:PostHits]
Scope=Entity
Min=0
Max=2
Initial=0
[Entity:Unit]
Vitality.MaxHP=100
Events=Hit,Protect,Observe
[Event:Hit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,20)
[Event:Protect]
Event=OnPreArmorDamage
Effect=Eff_SetModifier(Self,Self,DamageTaken,0)
[Event:Observe]
Event=OnPostTakeDamage
Effect=Eff_AddCounter(Self,PostHits,1)
";
    let compiled = compile_ini("pre-armor-modifier.ini", ini).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let hits = compiled.symbols.counter("PostHits").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[Command::Spawn {
        template: unit,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_int(0),
            y: SimFixed::from_int(0),
        },
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    assert_eq!(sim.health(entity), Some((100, 100)));
    assert_eq!(sim.counter(ScopeTarget::Entity(entity), hits), Some(0));
}

#[test]
fn synchronous_values_use_prestate_and_post_damage_reports_actual_health_loss() {
    let compiled = compile_ini("damage-value-prestate.ini", r"
[Counter:Before]
Scope=Entity
Min=-1000
Max=1000
Initial=0
[Counter:Fraction]
Scope=Entity
Min=-1000
Max=1000
Initial=0
[Counter:Dealt]
Scope=House
Min=0
Max=1000
Initial=0
[ValueExpr:Health]
Expr=HP(Self)
[ValueExpr:Fraction]
Expr=-1.75
[ValueExpr:Replacement]
Expr=200
[ValueExpr:Actual]
Expr=DamageContext.Final
[Entity:Unit]
Vitality.MaxHP=100
Events=Hit,Rewrite,Save,Observe
[Event:Hit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,20)
[Event:Rewrite]
Event=OnPreTakeDamage
Order=0
Effect=Eff_AddCounter(Self,Before,Health),Eff_AddCounter(Self,Fraction,Fraction),Eff_SetDamage(Replacement)
[Event:Save]
Event=OnPreFatalDamage
Effect=Eff_PreventDeath()
[Event:Observe]
Event=OnPostTakeDamage
Effect=Eff_AddCounter(OwnerHouse,Dealt,Actual)
").unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let dealt = compiled.symbols.counter("Dealt").unwrap();
    let before = compiled.symbols.counter("Before").unwrap();
    let fraction = compiled.symbols.counter("Fraction").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[Command::Spawn {
        template: unit,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_int(0),
            y: SimFixed::from_int(0),
        },
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    assert_eq!(sim.health(entity), Some((1, 100)));
    assert_eq!(sim.counter(ScopeTarget::Entity(entity), before), Some(100));
    assert_eq!(sim.counter(ScopeTarget::Entity(entity), fraction), Some(-1));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), dealt), Some(99));
}

#[test]
fn two_layers_use_explicit_order_and_share_the_prestate_with_equal_order_rules() {
    for (outer, inner) in [("A", "Z"), ("Z", "A")] {
        let source = format!(
            r"
[Counter:Outer]
Scope=Entity
Min=0
Max=25
Initial=25
[Counter:Inner]
Scope=Entity
Min=0
Max=80
Initial=80
[Counter:Observed]
Scope=Entity
Min=0
Max=100
Initial=0
[Entity:Unit]
Vitality.MaxHP=100
Events=Hit,{outer},{inner},Observe
[Event:Hit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,100)
[Event:{outer}]
Event=OnPreArmorDamage
Order=-1
Effect=Eff_SetDamage(Sub(DamageContext.Final,Counter(Self,Outer))),Eff_AddCounter(Self,Outer,-25)
[Event:{inner}]
Event=OnPreArmorDamage
Order=0
Condition=Cond_ValueGTE(DamageContext.Absorbed,25)
Effect=Eff_SetDamage(0),Eff_AddCounter(Self,Inner,Sub(0,DamageContext.Final))
[Event:Observe]
Event=OnPreArmorDamage
Order=0
Condition=Cond_ValueLT(Counter(Self,Outer),1)
Effect=Eff_SetCounter(Self,Observed,DamageContext.Final)
"
        );
        let compiled = compile_ini("ordered-shield-layers.ini", &source).unwrap();
        let unit = compiled.symbols.template("Unit").unwrap();
        let mut sim = Sim::new(compiled.rules, 1);
        sim.step(&[Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_int(0),
                y: SimFixed::from_int(0),
            },
        }])
        .unwrap();
        let entity = sim.entities().next().unwrap();
        assert_eq!(sim.health(entity), Some((100, 100)));
        for (name, expected) in [("Outer", 0), ("Inner", 5), ("Observed", 75)] {
            assert_eq!(
                sim.counter(
                    ScopeTarget::Entity(entity),
                    compiled.symbols.counter(name).unwrap()
                ),
                Some(expected)
            );
        }
        assert!(sim.diagnostics().is_empty());
    }
}

#[test]
fn armor_factor_and_counter_debit_handle_full_i64_inputs() {
    let compiled = compile_ini(
        "large-shield.ini",
        r"
[Armor:Shield]
[Warhead:Hit]
Verses=Shield(200%)
[Counter:Barrier]
Scope=Entity
Min=-9223372036854775808
Max=9223372036854775807
Initial=9223372036854775807
[Entity:Unit]
Vitality.MaxHP=100
Events=Hit,Shield
[Event:Hit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,9223372036854775807,Warhead=Hit)
[Event:Shield]
Event=OnPreArmorDamage
Order=0
Effect=Eff_SetDamage(0),Eff_AddCounter(Self,Barrier,Sub(0,Floor(Mul(DamageContext.Final,ArmorFactor(Shield)))))
",
    )
    .unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let counter = compiled.symbols.counter("Barrier").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[Command::Spawn {
        template: unit,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_int(0),
            y: SimFixed::from_int(0),
        },
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    assert_eq!(sim.health(entity), Some((100, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::Entity(entity), counter),
        Some(-i64::MAX)
    );
}
