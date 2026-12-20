// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const RULES: &str = include_str!("../../../../tests/fixtures/skirmish-regression/rules.ini");
const VALID: &str = "[Commander:1]\nPeriod=15\nWork=100\nOrders=Build,Place,Harvest,Attack,Cast,Rally\n\
[Order:Build]\nKind=Request\nCaster=Yard\nAbility=BuildPowerPlant\nPriority=5\nWeight=2\nWhen=CounterAtLeast(Money,75),CounterBelow(Money,1000),OwnAtLeast(Yard,1),OwnBelow(PowerReady,1),PowerAtLeast(Money,Money,0)\n\
[Order:Place]\nKind=Place\nSubject=PowerPlant\nAbility=PlacePowerPlant\nAnchor=Yard\nRadius=10\nToward=OreField\n\
[Order:Harvest]\nKind=Gather\nUnit=HarvesterUnit\nResource=OreField\n\
[Order:Attack]\nKind=Team\nMembers=Count(Infantry,3),Count(Tank,2)\nRally=Yard\nTarget=BaseCore\nReplan=30\n\
[Order:Cast]\nKind=Cast\nCaster=PowerPlant\nAbility=PlacePowerPlant\nTarget=Yard\nAim=Cell\n\
[Order:Rally]\nKind=Rally\nCaster=Barracks\nTarget=Yard\nRadius=2\n";

fn compile(text: &str) -> Result<AiPlan, IniError> {
    let rules = engine_schema::compile_ini("rules.ini", RULES).unwrap();
    AiPlan::compile("ai.ini", text, &rules.rules, &rules.symbols, 2)
}

#[test]
fn resolves_all_order_and_condition_forms() {
    let plan = compile(VALID).unwrap();
    assert_eq!(plan.commanders.len(), 1);
    let commander = &plan.commanders[0];
    assert_eq!(commander.house, HouseId(1));
    assert_eq!(
        (commander.period, commander.work, commander.orders.len()),
        (15, 100, 6)
    );
    assert_eq!(commander.orders[0].conditions.len(), 5);
    assert!(matches!(
        commander.orders[1].order,
        Order::Place {
            toward: Some(_),
            ..
        }
    ));
    assert!(
        matches!(&commander.orders[3].order, Order::Team { members, .. } if members.len() == 2)
    );
    assert!(matches!(
        commander.orders[4].order,
        Order::Cast { aim: Aim::Cell, .. }
    ));
}

#[test]
fn named_conditions_resolve_only_condition_symbols() {
    let rules = engine_schema::compile_ini(
        "rules.ini",
        &(RULES.to_owned()
            + "\n[Condition:Enough]\nOp=Cond_ValueGTE(Counter(OwnerHouse,Money),75)\n"),
    )
    .unwrap();
    let ai = VALID.replace("CounterAtLeast(Money,75)", "Condition(Enough)");
    let plan = AiPlan::compile("ai.ini", &ai, &rules.rules, &rules.symbols, 2).unwrap();
    assert!(matches!(
        plan.commanders[0].orders[0].conditions[0],
        Condition::Named(_)
    ));
    for missing in ["Missing", "Money"] {
        let text = ai.replace("Condition(Enough)", &format!("Condition({missing})"));
        let error = AiPlan::compile("ai.ini", &text, &rules.rules, &rules.symbols, 2).unwrap_err();
        assert!(error.message.contains("unknown condition"));
    }
}

#[test]
fn request_accepts_active_non_production_ability() {
    let text = "[Commander:0]\nPeriod=1\nWork=1\nOrders=Deploy\n\
[Order:Deploy]\nKind=Request\nCaster=MCV\nAbility=Deploy\n";
    let plan = compile(text).unwrap();
    assert!(matches!(
        plan.commanders[0].orders[0].order,
        Order::Request { .. }
    ));
}

#[test]
fn commander_order_limit_allows_classic_plan_and_rejects_overflow() {
    let config = |count: usize| {
        let names: Vec<_> = (0..count).map(|i| format!("Order{i}")).collect();
        let mut text = format!(
            "[Commander:0]\nPeriod=1\nWork=1\nOrders={}\n",
            names.join(",")
        );
        for name in names {
            text.push_str(&format!(
                "[Order:{name}]\nKind=Request\nCaster=MCV\nAbility=Deploy\n"
            ));
        }
        text
    };
    for count in [22, 64] {
        let plan = compile(&config(count)).unwrap();
        assert_eq!(plan.commanders[0].orders.len(), count);
    }
    let error = compile(&config(65)).unwrap_err();
    assert_eq!((error.line, error.message.as_str()), (4, "too many orders"));
}

#[test]
fn rejects_invalid_references_types_and_unknown_fields_with_lines() {
    for (text, needle, offending) in [
        (
            VALID.replace("CounterAtLeast(Money,75)", "CounterAtLeast(OreLoad,75)"),
            "House scope",
            "When=",
        ),
        (
            VALID.replace("Ability=BuildPowerPlant", "Ability=PlacePowerPlant"),
            "without cast steps",
            "Ability=PlacePowerPlant",
        ),
        (
            VALID.replace("Aim=Cell", "Aim=Entity"),
            "matching cast input",
            "Ability=PlacePowerPlant",
        ),
        (
            VALID.replace("Toward=OreField", "Toward=Missing"),
            "unknown tile resource",
            "Toward=Missing",
        ),
        (
            VALID.replace("Work=100", "Work=0"),
            "out of range",
            "Work=0",
        ),
        (
            VALID.replace("Priority=5", "Priority=5\nTypo=1"),
            "unknown or unused field",
            "Typo=1",
        ),
    ] {
        let error = compile(&text).unwrap_err();
        assert!(error.message.contains(needle), "{error}");
        assert_eq!(error.source, "ai.ini");
        assert!(
            text.lines()
                .nth(error.line - 1)
                .unwrap()
                .starts_with(offending),
            "{error}"
        );
    }
}

#[test]
fn rejects_unreferenced_duplicate_and_malformed_entries() {
    for text in [
        VALID.replace("Build,Place,Harvest,Attack,Cast,Rally", "Build,Build"),
        VALID.replace(
            "Build,Place,Harvest,Attack,Cast,Rally",
            "Build,Place,Harvest,Attack,Cast",
        ),
        VALID.replace(
            "Count(Infantry,3),Count(Tank,2)",
            "Count(Infantry,3),Count(Infantry,2)",
        ),
        VALID.replace("OwnBelow(PowerReady,1)", "OwnBelow(PowerReady,1),"),
        VALID.replace("[Commander:1]", "[Commander:2]"),
        VALID.replace("Radius=10", "Radius=257"),
    ] {
        assert!(compile(&text).is_err(), "accepted {text}");
    }
}

#[test]
fn team_threat_avoidance_is_explicit_and_zero_is_a_noop() {
    for (fields, expected) in [
        ("", None),
        ("AvoidThreats=yes\n", None),
        ("AvoidThreats=yes\nThreatAvoidanceCoefficient=0\n", None),
        ("AvoidThreats=no\nThreatAvoidanceCoefficient=9\n", None),
        ("AvoidThreats=yes\nThreatAvoidanceCoefficient=9\n", Some(9)),
        (
            "AvoidThreats=yes\nThreatAvoidanceCoefficient=4294967295\n",
            Some(u32::MAX),
        ),
    ] {
        let text = VALID.replace("Replan=30\n", &format!("Replan=30\n{fields}"));
        let plan = compile(&text).unwrap();
        let Order::Team {
            threat_avoidance_coefficient,
            ..
        } = &plan.commanders[0].orders[3].order
        else {
            panic!("expected team")
        };
        assert_eq!(
            threat_avoidance_coefficient.map(|value| value.get()),
            expected
        );
    }
    for fields in [
        "AvoidThreats=maybe",
        "ThreatAvoidanceCoefficient=-1",
        "ThreatAvoidanceCoefficient=4294967296",
    ] {
        let text = VALID.replace("Replan=30\n", &format!("Replan=30\n{fields}\n"));
        assert!(compile(&text).is_err(), "accepted {fields}");
    }
}
