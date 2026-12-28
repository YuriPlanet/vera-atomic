// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    ActorSelector, AreaLayer, EffectOp, EventId, EventOp, ModifierKind, RuleKind, StatusId,
    compile_ini,
};

fn id(c: &engine_schema::Compilation, kind: RuleKind, name: &str) -> u32 {
    c.symbols
        .iter()
        .find(|s| s.kind == kind && s.name == name)
        .unwrap()
        .id
}

#[test]
fn status_fields_and_operations_compile_to_typed_tables() {
    let source = "[Condition:Enabled]\nOp=Cond_Always\n[Condition:Keep]\nOp=Cond_Always\n[Event:Pulse]\nEvent=OnCustomSignal(Pulse)\n[Event:Hit]\nEvent=OnPreTakeDamage\n[Status:Boost]\nModifiers=MoveSpeed(0.5),WeaponDamage(1.5)\nPeriod=3\nPulse=Pulse\nDamageResponse=Hit\nDisableValidator=Enabled\nRemoveValidator=Keep\n[Entity:Unit]\nStatuses=Boost\n[Effect:Apply]\nOp=Eff_ApplyStatus(Target,Boost)\n[Effect:Remove]\nOp=Eff_RemoveStatus(Self,Boost)\n";
    let c = compile_ini("test", source).unwrap();
    let status = &c.rules.statuses[0];
    assert_eq!(
        status.modifiers,
        vec![
            (ModifierKind::WeaponDamage, 3_i64 << 31),
            (ModifierKind::MoveSpeed, 1_i64 << 31)
        ]
    );
    assert_eq!(status.period, Some(3));
    assert_eq!(
        status.pulse,
        Some(EventId(id(&c, RuleKind::Event, "Pulse")))
    );
    assert_eq!(
        status.damage_response,
        Some(EventId(id(&c, RuleKind::Event, "Hit")))
    );
    assert_eq!(
        status.disable_validator.unwrap().0,
        id(&c, RuleKind::Condition, "Enabled")
    );
    assert_eq!(
        status.remove_validator.unwrap().0,
        id(&c, RuleKind::Condition, "Keep")
    );
    assert_eq!(c.rules.entities[0].statuses, vec![StatusId(0)]);
    assert_eq!(
        c.rules.effects[id(&c, RuleKind::Effect, "Apply") as usize].op,
        Some(EffectOp::ApplyStatus(ActorSelector::Target, StatusId(0)))
    );
    assert_eq!(
        c.rules.effects[id(&c, RuleKind::Effect, "Remove") as usize].op,
        Some(EffectOp::RemoveStatus(ActorSelector::Self_, StatusId(0)))
    );
}

#[test]
fn malformed_statuses_and_references_fail_compilation() {
    for fields in [
        "Period=3",
        "Pulse=E",
        "Period=0\nPulse=E",
        "Period=-1\nPulse=E",
        "Period=1\nPulse=Missing",
        "DamageResponse=Missing",
        "DisableValidator=Missing",
        "RemoveValidator=Missing",
        "Modifiers=MoveSpeed(-1)",
        "Modifiers=MoveSpeed(1),MoveSpeed(2)",
        "Modifiers=Unknown(1)",
        "Modifiers=MoveSpeed()",
    ] {
        let input = format!("[Event:E]\nEvent=OnSpawn\n[Status:S]\n{fields}\n");
        assert!(compile_ini("invalid", &input).is_err(), "{fields}");
    }
    assert!(compile_ini("invalid", "[Entity:E]\nStatuses=Missing\n").is_err());
    assert!(
        compile_ini(
            "invalid",
            "[Effect:E]\nOp=Eff_ApplyStatus(Target,Missing)\n"
        )
        .is_err()
    );
}

#[test]
fn point_defense_preset_and_compatibility_expand_identically() {
    let explicit = compile_ini("explicit", "[Entity:Unit]\n@Preset=PointDefense(2.5)\n").unwrap();
    let compat = compile_ini("compat", "[Entity:Unit]\nInterceptor.Range=2.5\n").unwrap();
    assert_eq!(explicit.rules.to_bytes(), compat.rules.to_bytes());
    let status = &explicit.rules.statuses[0];
    assert_eq!(status.period, Some(15));
    let pulse = status.pulse.unwrap();
    assert_eq!(
        explicit.rules.events[pulse.0 as usize].event,
        EventOp::CustomSignal(pulse)
    );
    assert!(explicit.rules.entities[0].events.is_empty());
    assert_eq!(explicit.rules.entities[0].statuses, vec![StatusId(0)]);
    let area = explicit.rules.search_areas[0];
    assert_eq!(area.radius, 5_i64 << 31);
    assert_eq!(area.layer, Some(AreaLayer::Air));
    assert_eq!(
        area.index_tag.unwrap().0,
        id(&explicit, RuleKind::Tag, "Interceptable")
    );
    assert!(area.target_filter.is_some());
    assert_eq!(
        explicit.rules.effects[0].op,
        Some(EffectOp::DestroyEntity(ActorSelector::Target))
    );
    for bad in ["-1", "65", "bad"] {
        assert!(compile_ini("bad", &format!("[Entity:U]\nInterceptor.Range={bad}\n")).is_err());
    }
}

#[test]
fn shield_delay_requires_a_positive_value_in_both_forms() {
    for input in [
        "@Preset=StandardShield(Max=300,IdleDelay=0)",
        "Shield.Strength=300\nShield.IdleRate=0",
    ] {
        assert!(compile_ini("bad", &format!("[Entity:U]\n{input}\n")).is_err());
    }
    for input in [
        "@Preset=StandardShield(Max=300,IdleDelay=1)",
        "Shield.Strength=300\nShield.IdleRate=1",
    ] {
        assert!(compile_ini("ok", &format!("[Entity:U]\n{input}\n")).is_ok());
    }
}

#[test]
fn preset_fixed_boolean_and_list_arguments_use_common_parsers() {
    let common = "[Preset:Test]\nArguments=Radius,Enabled,Tags\nRequired=Radius,Enabled,Tags\nType.Radius=Fixed\nMin.Radius=0.5\nMax.Radius=2\nType.Enabled=Bool\nType.Tags=List\nTemplates=TestArea,TestFilter\n[PresetSection:TestArea]\nKind=SearchArea\nName=Area\nRadius=${Radius}\n[PresetSection:TestFilter]\nKind=Filter\nName=Filter\nRequireTags=${Tags}\n[Tag:A]\n[Tag:B]\n";
    let call = |args: &str| format!("{common}[Entity:E]\n@Preset=Test({args})\n");
    assert!(compile_ini("ok", &call("Radius=1.5,Enabled=yes,Tags=(A,B)")).is_ok());
    for args in [
        "Radius=0.25,Enabled=yes,Tags=(A,B)",
        "Radius=1,Enabled=maybe,Tags=(A,B)",
        "Radius=1,Enabled=yes,Tags=(A,,B)",
    ] {
        assert!(compile_ini("bad", &call(args)).is_err(), "{args}");
    }
}
#[test]
fn status_ids_are_not_affected_by_other_section_kinds() {
    let base = compile_ini("base", "[Status:A]\n[Status:Z]\n[Entity:U]\nStatuses=Z\n").unwrap();
    let extra = compile_ini(
        "extra",
        "[Effect:A]\nOp=Eff_DestroyEntity(Self)\n[Status:A]\n[Status:Z]\n[Entity:U]\nStatuses=Z\n",
    )
    .unwrap();
    assert_eq!(
        id(&base, RuleKind::Status, "Z"),
        id(&extra, RuleKind::Status, "Z")
    );
    assert_eq!(
        base.rules.entities[0].statuses,
        extra.rules.entities[0].statuses
    );
}

#[test]
fn clear_orders_on_activate_is_opt_in_independent_of_order_blocking() {
    let parse = |v: &str| {
        compile_ini(
            "status.ini",
            &format!("[Status:Outage]\nBlockOrders=yes\n{v}"),
        )
    };
    let default = parse("").unwrap();
    let explicit = parse("ClearOrdersOnActivate=no").unwrap();
    assert_eq!(default.rules, explicit.rules);
    let opted = parse("ClearOrdersOnActivate=yes").unwrap();
    assert_ne!(default.rules.to_bytes(), opted.rules.to_bytes());
    assert!(opted.rules.statuses[0].policy.clear_orders_on_activate);
    assert!(parse("ClearOrdersOnActivate=sometimes").is_err());
    let independent =
        compile_ini("status.ini", "[Status:Disarm]\nClearOrdersOnActivate=yes\n").unwrap();
    assert!(!independent.rules.statuses[0].policy.block_orders);
}
