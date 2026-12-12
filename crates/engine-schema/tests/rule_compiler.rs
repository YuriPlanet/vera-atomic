// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    ActorSelector as A, ConditionOp as C, EffectOp as E, EventOp, IniLayer, RuleKind,
    compile_layers,
};

const FIXTURES: [(&str, &str); 6] = [
    (
        "weapons.ini",
        include_str!("fixtures/rule_compiler/01_weapons.ini"),
    ),
    (
        "harvesting.ini",
        include_str!("fixtures/rule_compiler/02_harvesting.ini"),
    ),
    (
        "shield.ini",
        include_str!("fixtures/rule_compiler/03_shield.ini"),
    ),
    (
        "chronosphere.ini",
        include_str!("fixtures/rule_compiler/04_chronosphere.ini"),
    ),
    (
        "factory.ini",
        include_str!("fixtures/rule_compiler/05_factory.ini"),
    ),
    (
        "reward.ini",
        include_str!("fixtures/rule_compiler/06_production_reward.ini"),
    ),
];

fn compile(name: &str, text: &str) -> engine_schema::RuleCompilation {
    compile_layers(&[IniLayer { name, text }])
        .unwrap_or_else(|errors| panic!("{name}: {errors:#?}"))
}

fn id(c: &engine_schema::RuleCompilation, kind: RuleKind, name: &str) -> usize {
    c.symbols
        .iter()
        .find(|s| s.kind == kind && s.name == name)
        .unwrap()
        .id as usize
}

#[test]
fn six_independent_fixtures_produce_deterministic_programs() {
    for (name, input) in FIXTURES {
        let compiled = compile(name, input);
        let bytes = compiled.rules.to_bytes();
        assert!(bytes.len() > 8, "{name}");
        assert_eq!(
            bytes,
            compile("renamed.ini", input).rules.to_bytes(),
            "{name}"
        );
        assert!(!compiled.rules.entities.is_empty(), "{name}");
    }
    let changed = FIXTURES[1].1.replace("Money,25", "Money,26");
    assert_ne!(
        compile("changed.ini", &changed).rules.to_bytes(),
        compile(FIXTURES[1].0, FIXTURES[1].1).rules.to_bytes()
    );
}

#[test]
fn numeric_binary_version_and_little_endian_layout_are_stable() {
    let bytes = compile("empty.ini", "").rules.to_bytes();
    let mut expected = vec![0x56, 0x41, 0, 45];
    // Zero tags, followed by the empty tables and elevation model.
    expected.extend_from_slice(&[0; 28 * 4]);
    expected.extend_from_slice(&[0, 0, 0, 0, 1]); // heuristic, closure, smoothing, formation, tie
    expected.extend_from_slice(&0_u32.to_le_bytes());
    expected.extend_from_slice(&6_u16.to_le_bytes());
    expected.extend_from_slice(&3_u16.to_le_bytes());
    expected.extend_from_slice(&1000_u32.to_le_bytes());
    expected.extend_from_slice(&1004_u32.to_le_bytes());
    expected.extend_from_slice(&[1, 0, 0, 0]); // target cost and three policies
    expected.extend_from_slice(&8_u16.to_le_bytes());
    expected.extend_from_slice(&20_u32.to_le_bytes());
    for value in [0_u32, 3, 999] {
        expected.extend_from_slice(&value.to_le_bytes());
    }
    expected.extend_from_slice(&25_u16.to_le_bytes()); // route-around budget percentage
    for value in [7_u32, 0] {
        expected.extend_from_slice(&value.to_le_bytes());
    }
    expected.extend_from_slice(&10_u16.to_le_bytes());
    expected.extend_from_slice(&[0, 1, 2]);
    expected.extend_from_slice(&[2, 1, 1]); // scatter depth, shared slots, pre-contact
    expected.extend_from_slice(&[0; 8]); // empty surface spans and links
    expected.extend_from_slice(&[0, 0, 1, 0]); // disabled fog, ShroudAndFog, shared, no radar condition
    assert_eq!(bytes, expected);

    let bytes = compile(
        "counter.ini",
        "[Counter:C]\nScope=House\nMin=-2\nMax=258\nInitial=1\n",
    )
    .rules
    .to_bytes();
    let mut expected = vec![0x56, 0x41, 0, 45];
    expected.extend_from_slice(&0u32.to_le_bytes()); // tags
    expected.extend_from_slice(&1u32.to_le_bytes()); // counters
    expected.push(1); // House
    expected.extend_from_slice(&(-2i64).to_le_bytes());
    expected.extend_from_slice(&258i64.to_le_bytes());
    expected.extend_from_slice(&1i64.to_le_bytes());
    expected.extend_from_slice(&[0; 26 * 4]);
    expected.extend_from_slice(&[0, 0, 0, 0, 1]); // heuristic, closure, smoothing, formation, tie
    expected.extend_from_slice(&0_u32.to_le_bytes());
    expected.extend_from_slice(&6_u16.to_le_bytes());
    expected.extend_from_slice(&3_u16.to_le_bytes());
    expected.extend_from_slice(&1000_u32.to_le_bytes());
    expected.extend_from_slice(&1004_u32.to_le_bytes());
    expected.extend_from_slice(&[1, 0, 0, 0]); // target cost and three policies
    expected.extend_from_slice(&8_u16.to_le_bytes());
    expected.extend_from_slice(&20_u32.to_le_bytes());
    for value in [0_u32, 3, 999] {
        expected.extend_from_slice(&value.to_le_bytes());
    }
    expected.extend_from_slice(&25_u16.to_le_bytes()); // route-around budget percentage
    for value in [7_u32, 0] {
        expected.extend_from_slice(&value.to_le_bytes());
    }
    expected.extend_from_slice(&10_u16.to_le_bytes());
    expected.extend_from_slice(&[0, 1, 2]);
    expected.extend_from_slice(&[2, 1, 1]); // scatter depth, shared slots, pre-contact
    expected.extend_from_slice(&[0; 8]); // empty surface spans and links
    expected.extend_from_slice(&[0, 0, 1, 0]); // default fog configuration
    assert_eq!(bytes, expected);
}
#[test]
fn fixtures_link_typed_rules_across_all_six_examples() {
    let c = compile(FIXTURES[0].0, FIXTURES[0].1);
    let tank = &c.rules.entities[id(&c, RuleKind::Entity, "HTNK_EX")];
    let ability = &c.rules.abilities[tank.abilities[0].0 as usize];
    let projectile = id(&c, RuleKind::Entity, "Proj_120mm_Entity") as u32;
    assert_eq!(
        ability.effects,
        vec![E::SpawnEntity(engine_schema::TemplateId(projectile))]
    );
    let ground = id(&c, RuleKind::Tag, "Ground") as u32;
    assert_eq!(
        ability.select_conditions,
        vec![C::HasTag {
            actor: A::Target,
            tag: engine_schema::TagId(ground),
            present: true
        }]
    );

    let c = compile(FIXTURES[1].0, FIXTURES[1].1);
    let refinery = &c.rules.entities[id(&c, RuleKind::Entity, "PROC_EX")];
    let docked = &c.rules.events[refinery.events[0].0 as usize];
    assert_eq!(docked.event, EventOp::PeriodicTick(1));
    let unload = id(&c, RuleKind::Effect, "UnloadTransfer") as u32;
    let area = id(&c, RuleKind::SearchArea, "Area_Unload") as u32;
    assert!(docked.effects.contains(&E::SearchArea(
        A::Self_,
        engine_schema::SearchAreaId(area),
        engine_schema::EffectId(unload)
    )));
    assert!(matches!(
        c.rules.effects[unload as usize].op,
        Some(E::TransferCounterScaled(
            A::Target,
            _,
            A::OwnerHouse,
            _,
            25,
            None
        ))
    ));
    let filter = &c.rules.filters[id(&c, RuleKind::Filter, "Filter_OwnHarvester")];
    assert!(
        filter
            .conditions
            .contains(&C::SameOwner(A::Self_, A::Target))
    );

    let c = compile(FIXTURES[2].0, FIXTURES[2].1);
    let unit = &c.rules.entities[id(&c, RuleKind::Entity, "Shield_Unit")];
    let absorb = &c.rules.events[unit.events[0].0 as usize];
    let regen_id = id(&c, RuleKind::Event, "Shield_Unit_ShieldRegen") as u32;
    assert_eq!(absorb.event, EventOp::PreTakeDamage);
    assert!(absorb.effects.contains(&E::SignalAfter(
        A::Self_,
        engine_schema::EventId(regen_id),
        90
    )));
    let regen = &c.rules.events[regen_id as usize];
    assert_eq!(
        regen.event,
        EventOp::CustomSignal(engine_schema::EventId(regen_id))
    );
    assert!(
        regen
            .effects
            .iter()
            .any(|op| matches!(op, E::SignalAfterIf(A::Self_, e, 15, _) if e.0 == regen_id))
    );
    let condition = regen
        .effects
        .iter()
        .find_map(|op| match op {
            E::SignalAfterIf(_, _, _, condition) => Some(*condition),
            _ => None,
        })
        .unwrap();
    let shield = engine_schema::CounterId(id(&c, RuleKind::Counter, "Shield_Unit_Shield") as u32);
    assert_eq!(
        c.rules.conditions[condition.0 as usize].op,
        Some(C::CompareValue {
            left: engine_schema::ValueInput::Counter(A::Self_, shield),
            comparison: engine_schema::CounterComparison::Less,
            right: engine_schema::ValueInput::Integer(300),
        })
    );
    assert!(
        c.rules
            .events
            .iter()
            .all(|e| !matches!(e.event, EventOp::PeriodicTick(_)))
    );
    let bar = &c.rules.ui_bindings[unit.ui_bindings[0].0 as usize];
    assert_eq!(
        bar.visual_slot.unwrap().0,
        id(&c, RuleKind::UiSlot, "StatusBar_Blue") as u32
    );

    let c = compile(FIXTURES[3].0, FIXTURES[3].1);
    let building = &c.rules.entities[id(&c, RuleKind::Entity, "GAWEAP_CHRONO")];
    let ability = &c.rules.abilities[building.abilities[0].0 as usize];
    let source = &c.rules.cast_steps[ability.cast_steps[0].0 as usize];
    let dest = &c.rules.cast_steps[ability.cast_steps[1].0 as usize];
    assert_eq!(source.input, Some(engine_schema::CastInput::Cell));
    assert_eq!(
        source.capture_area.unwrap().0 as usize,
        id(&c, RuleKind::SearchArea, "Area_Chrono")
    );
    assert_eq!(dest.input, Some(engine_schema::CastInput::Cell));
    assert!(dest.effects.contains(&E::Relocate(
        A::TargetGroup,
        engine_schema::DestinationSelector::TargetCell
    )));
    assert!(dest.effects.contains(&E::SetTag {
        actor: A::TargetGroup,
        tag: engine_schema::TagId(id(&c, RuleKind::Tag, "Tag_ChronoSick") as u32),
        present: true,
    }));

    let c = compile(FIXTURES[4].0, FIXTURES[4].1);
    let button = &c.rules.ui_buttons[id(&c, RuleKind::UiButton, "UiBtn_Build_MTNK")];
    let ability_id = id(&c, RuleKind::Ability, "Abil_Produce_MTNK") as u32;
    assert!(matches!(
        button.visible_conditions.as_slice(),
        [C::OwnerHasEntityWithTag(_)]
    ));
    let ability = &c.rules.abilities[ability_id as usize];
    assert_eq!(ability.cost_mode, Some(engine_schema::CostMode::Prepay));
    assert_eq!(ability.cost.unwrap().amount, 100);
    let factory = &c.rules.entities[id(&c, RuleKind::Entity, "NAWEAP")];
    assert!(factory.abilities.iter().any(|a| a.0 == ability_id));
    let blueprint = &c.rules.entities[id(&c, RuleKind::Entity, "Blueprint_Building_Base")];
    assert_eq!(blueprint.blueprint, Some(true));
    assert_eq!(blueprint.footprint, [(0, 0), (1, 0)]);
    let link = &c.rules.data_links[ability.data_links[0].0 as usize];
    assert!(link.conditions.iter().any(|op| matches!(
        op,
        C::HasTag {
            actor: A::Source,
            present: true,
            ..
        }
    )));

    let c = compile(FIXTURES[5].0, FIXTURES[5].1);
    let trigger = &c.rules.entities[id(&c, RuleKind::Entity, "E2")];
    let notify_id = engine_schema::EventId(id(&c, RuleKind::Event, "NARADR_ProducedNotify") as u32);
    assert!(trigger.events.contains(&notify_id));
    let notify = &c.rules.events[notify_id.0 as usize];
    assert_eq!(notify.event, EventOp::ProducedFromFactory);
    assert!(
        notify
            .conditions
            .contains(&C::OwnerHasEntityWithTag(engine_schema::TagId(id(
                &c,
                RuleKind::Tag,
                "Tech_Radar"
            )
                as u32)))
    );
    let counter =
        engine_schema::CounterId(id(&c, RuleKind::Counter, "NARADR_ProducedCount") as u32);
    assert_eq!(
        c.rules.counters[counter.0 as usize].scope,
        engine_schema::Scope::House
    );
    assert!(notify.effects.contains(&E::AddCounter {
        actor: A::OwnerHouse,
        counter,
        delta: engine_schema::ValueInput::Integer(1),
    }));
    let reward = id(&c, RuleKind::Ability, "NARADR_RewardAbility");
    assert_eq!(
        c.rules.abilities[reward].produce_entity.unwrap().0 as usize,
        id(&c, RuleKind::Entity, "HTNK")
    );
}
#[test]
fn shield_preset_legacy_and_explicit_atoms_are_byte_identical() {
    let explicit = "[Entity:Shield_Unit]\nVitality.MaxHP=300\n@Preset=StandardShield(Max=300,RegenPerSec=10,IdleDelay=90,BarColor=Blue)\n";
    let legacy = "[Entity:Shield_Unit]\nVitality.MaxHP=300\nShield.Strength=300\nShield.Respawn=10\nShield.RespawnRate=15\nShield.IdleRate=90\n";
    let expected = compile(FIXTURES[2].0, FIXTURES[2].1).rules.to_bytes();
    assert_eq!(expected, compile("preset.ini", explicit).rules.to_bytes());
    assert_eq!(expected, compile("legacy.ini", legacy).rules.to_bytes());
    let atomic_program = compile(FIXTURES[2].0, FIXTURES[2].1).rules;
    assert_eq!(atomic_program, compile("preset.ini", explicit).rules);
    assert_eq!(atomic_program, compile("legacy.ini", legacy).rules);
    let positional = "[Entity:Shield_Unit]\nVitality.MaxHP=300\n@Preset=StandardShield(300)\n";
    assert_eq!(
        expected,
        compile("positional.ini", positional).rules.to_bytes()
    );
    assert_eq!(atomic_program, compile("positional.ini", positional).rules);
}

fn compile_with_milestone(
    name: &str,
    text: &str,
) -> Result<engine_schema::Compilation, Vec<engine_schema::Diagnostic>> {
    compile_layers(&[
        IniLayer {
            name: "production_milestone_preset.ini",
            text: include_str!("fixtures/rule_compiler/production_milestone_preset.ini"),
        },
        IniLayer { name, text },
    ])
}

#[test]
fn milestone_preset_is_available_only_if_authored_as_a_layer() {
    let preset = "[Tag:Tech_Radar]\n[Tag:BuildingTypes]\n[Tag:Factory_War]\n[Entity:E2]\n\
[Entity:NARADR]\nTags=BuildingTypes,Tech_Radar\n@Preset=ProductionMilestoneReward(TriggerTag=E2,Count=10,TargetFactoryTag=Factory_War,RewardUnit=HTNK,RadarTag=Tech_Radar)\n\
[Entity:NAWEAP]\nTags=BuildingTypes,Factory_War\nAbilities=NARADR_ProduceE2\n[Entity:HTNK]\n\
[Ability:NARADR_ProduceE2]\nTriggerMode=Active\nQueueManager=NARADR_ProductionQueue\nChargeTime=1\nProduceEntity=E2\n\
[QueueManager:NARADR_ProductionQueue]\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0),Offset(0,1)\n";
    assert!(engine_schema::compile_ini("preview.ini", preset).is_err());
    assert_eq!(
        compile(FIXTURES[5].0, FIXTURES[5].1).rules.to_bytes(),
        compile_with_milestone("preset.ini", preset)
            .unwrap()
            .rules
            .to_bytes()
    );
    assert_eq!(
        compile(FIXTURES[5].0, FIXTURES[5].1).rules,
        compile_with_milestone("preset.ini", preset).unwrap().rules
    );
}

#[test]
fn multiple_presets_expand_in_authored_order_and_allow_other_compatibility_fields() {
    let shield = "StandardShield(300)";
    let milestone = "ProductionMilestoneReward(TriggerTag=E2,Count=10,TargetFactoryTag=Factory_War,RewardUnit=HTNK)";
    let input = format!(
        "[Tag:Factory_War]\n[Entity:E2]\n[Entity:Factory]\nTags=Factory_War\n[Entity:HTNK]\n[Entity:HQ]\n@Preset={shield},{milestone}\n[QueueManager:HQ_ProductionQueue]\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n"
    );
    let compiled = compile_with_milestone("combined.ini", &input).unwrap();
    let entity = &compiled.rules.entities[id(&compiled, RuleKind::Entity, "HQ")];
    let events: Vec<_> = ["HQ_ShieldAbsorb", "HQ_ShieldRegen"]
        .iter()
        .map(|name| engine_schema::EventId(id(&compiled, RuleKind::Event, name) as u32))
        .collect();
    assert_eq!(entity.events, events);
    assert_eq!(entity.counters.len(), 1);
    assert_eq!(entity.ui_bindings.len(), 1);

    let reversed = input.replace(
        &format!("{shield},{milestone}"),
        &format!("{milestone},{shield}"),
    );
    let reversed = compile_with_milestone("reversed.ini", &reversed).unwrap();
    let entity = &reversed.rules.entities[id(&reversed, RuleKind::Entity, "HQ")];
    let events: Vec<_> = ["HQ_ShieldAbsorb", "HQ_ShieldRegen"]
        .iter()
        .map(|name| engine_schema::EventId(id(&reversed, RuleKind::Event, name) as u32))
        .collect();
    assert_eq!(entity.events, events);

    let mixed = input.replace(
        &format!("@Preset={shield},{milestone}"),
        &format!("Shield.Strength=300\n@Preset={milestone}"),
    );
    assert_eq!(
        compiled.rules,
        compile_with_milestone("mixed.ini", &mixed).unwrap().rules
    );
    let other = input.replace(
        &format!("@Preset={shield},{milestone}"),
        &format!(
            "Primary=Cannon\n@Preset={shield},{milestone}\n[Ability:Cannon]\nTriggerMode=Auto"
        ),
    );
    assert!(compile_with_milestone("other.ini", &other).is_ok());

    let conflict = input.replace(
        &format!("@Preset={shield},{milestone}"),
        &format!("Shield.Strength=300\n@Preset={milestone},{shield}"),
    );
    let errors = compile_with_milestone("conflict.ini", &conflict).unwrap_err();
    assert!(
        errors.iter().any(|e| e.source == "conflict.ini"
            && e.section == "Entity:HQ"
            && e.line == 7
            && e.message == "cannot combine preset StandardShield with compatibility fields"),
        "{errors:?}"
    );
    assert!(
        !errors.iter().any(|e| e
            .message
            .contains("cannot combine preset ProductionMilestoneReward")),
        "{errors:?}"
    );
}

#[test]
fn multiple_preset_lists_reject_malformed_calls_and_repeated_keys() {
    for value in [
        "",
        "StandardShield(300),",
        ",StandardShield(300)",
        "StandardShield(300),,Primary(Cannon)",
        "StandardShield(300),Primary(Cannon",
        "StandardShield(300),Primary",
    ] {
        let input = format!("[Entity:E]\n@Preset={value}\n");
        let errors = compile_layers(&[IniLayer {
            name: "bad.ini",
            text: &input,
        }])
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.source == "bad.ini" && e.section == "Entity:E" && e.line == 2),
            "{value}: {errors:?}"
        );
    }
    // The nested comma stays inside the second call, so argument validation reports it.
    let input = "[Entity:E]\n@Preset=StandardShield(300),Primary(Ability=Nested(A,B))\n";
    let errors = compile_layers(&[IniLayer {
        name: "nested.ini",
        text: input,
    }])
    .unwrap_err();
    assert!(
        errors.iter().any(|e| e
            .message
            .contains("invalid argument Ability for preset Primary")),
        "{errors:?}"
    );
    let input = "[Entity:E]\n@Preset=StandardShield(300)\n@Preset=Primary(Cannon)\n";
    let errors = compile_layers(&[IniLayer {
        name: "duplicate.ini",
        text: input,
    }])
    .unwrap_err();
    assert!(
        errors.iter().any(|e| e.source == "duplicate.ini"
            && e.section == "Entity:E"
            && e.line == 3
            && e.message == "empty or duplicate key in layer"),
        "{errors:?}"
    );
}

#[test]
fn primary_shorthand_and_explicit_ability_are_byte_identical() {
    let shorthand = "[Entity:Tank]\nPrimary=Cannon\n[Ability:Cannon]\nTriggerMode=Auto\n";
    let atomic = "[Entity:Tank]\nAbilities=Cannon\n[Ability:Cannon]\nTriggerMode=Auto\n";
    assert_eq!(
        compile("legacy.ini", shorthand).rules.to_bytes(),
        compile("atomic.ini", atomic).rules.to_bytes()
    );
    assert_eq!(
        compile("legacy.ini", shorthand).rules,
        compile("atomic.ini", atomic).rules
    );
}

#[test]
fn layers_and_malformed_inputs_report_source_section_and_line() {
    let base = "[Counter:C]\nScope=Entity\nMin=0\nMax=2\nInitial=0\n[Entity:E]\nCounters=C\n";
    let good = compile_layers(&[
        IniLayer {
            name: "base.ini",
            text: base,
        },
        IniLayer {
            name: "mod.ini",
            text: "[Counter:C]\nMax=3\n",
        },
    ])
    .unwrap();
    assert_ne!(
        good.rules.to_bytes(),
        compile("base.ini", base).rules.to_bytes()
    );
    let errors = compile_layers(&[IniLayer {
        name: "broken.ini",
        text: "[Entity:E]\nCounters=Missing\n",
    }])
    .unwrap_err();
    assert!(
        errors.iter().any(|e| e.source == "broken.ini"
            && e.section == "Entity:E"
            && e.line == 2
            && e.message.contains("Missing")),
        "{errors:?}"
    );
    let errors = compile_layers(&[IniLayer {
        name: "cycle.ini",
        text: "[Condition:A]\nAll=B\n[Condition:B]\nAll=A\n",
    }])
    .unwrap_err();
    assert!(
        errors.iter().any(|e| e.source == "cycle.ini"
            && e.section.starts_with("Condition:")
            && e.message.to_lowercase().contains("cycle")),
        "{errors:?}"
    );
}

#[test]
fn presets_reject_bad_arguments_and_generated_collisions() {
    for input in [
        "[Entity:E]\n@Preset=StandardShield(Max=oops)\n",
        "[Entity:E]\n@Preset=StandardShield(Max=300,Max=400)\n",
        "[Entity:E]\n@Preset=StandardShield(300,)\n",
        "[Entity:E]\n@Preset=StandardShield(300,,BarColor=White)\n",
        "[Entity:E]\n@Preset=StandardShield(Max=300)\n[Counter:E_Shield]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n",
    ] {
        let errors = compile_layers(&[IniLayer {
            name: "bad.ini",
            text: input,
        }])
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.source == "bad.ini" && e.section == "Entity:E" && e.line == 2),
            "{errors:?}"
        );
    }
}

#[test]
fn preset_metadata_rejects_malformed_lists() {
    let input = "[Preset:Broken]\nArguments=Value,,Other\n[Entity:E]\n@Preset=Broken(1)\n";
    let errors = compile_layers(&[IniLayer {
        name: "bad.ini",
        text: input,
    }])
    .unwrap_err();
    assert!(errors.iter().any(|e| e.source == "bad.ini"
        && e.section == "Preset:Broken"
        && e.line == 2
        && e.message.contains("empty list item")));
}

#[test]
fn custom_preset_arguments_defaults_bindings_and_overlays_are_data_driven() {
    let definitions = r#"
[Preset:ModCounter]
Arguments=Limit,Start,Marker
Required=Limit
Positional=Limit,Start
Type.Limit=Int
Min.Limit=1
Type.Start=Int
Min.Start=0
Default.Start=2
Default.Marker=Worker
Templates=ModCounter_Counter,ModCounter_Event
Bindings=ModCounter_Own,ModCounter_Workers
[PresetSection:ModCounter_Counter]
Kind=Counter
Name=${Entity}_ModCounter
Scope=Entity
Min=0
Max=${Limit}
Initial=${Start}
[PresetSection:ModCounter_Event]
Kind=Event
Name=${Entity}_ModEvent
Event=OnProducedFromFactory
Condition=Cond_Always
Effect=Eff_AddCounter(Self,${Entity}_ModCounter,1)
[PresetBinding:ModCounter_Own]
Select=Self
Field=Counters
Value=${Entity}_ModCounter
Mode=Append
[PresetBinding:ModCounter_Workers]
Select=Tag:${Marker}
Field=Events
Value=${Entity}_ModEvent
Mode=Append
[PresetCompat:LegacyModCounter]
Preset=ModCounter
Map.Limit=OldLimit
[Tag:Worker]
[Entity:WorkerUnit]
Tags=Worker
[Entity:HQ]
@Preset=ModCounter(7)
"#;
    let expanded = r#"
[Tag:Worker]
[Entity:WorkerUnit]
Tags=Worker
Events=HQ_ModEvent
[Entity:HQ]
Counters=HQ_ModCounter
[Counter:HQ_ModCounter]
Scope=Entity
Min=0
Max=7
Initial=2
[Event:HQ_ModEvent]
Event=OnProducedFromFactory
Condition=Cond_Always
Effect=Eff_AddCounter(Self,HQ_ModCounter,1)
"#;
    assert_eq!(
        compile("custom.ini", definitions).rules.to_bytes(),
        compile("expanded.ini", expanded).rules.to_bytes()
    );
    let compatibility = definitions.replace("@Preset=ModCounter(7)", "OldLimit=7");
    assert_eq!(
        compile("custom.ini", definitions).rules,
        compile("compat.ini", &compatibility).rules
    );
    let positional = definitions.replace("ModCounter(7)", "ModCounter(7,2)");
    assert_eq!(
        compile("custom.ini", definitions).rules.to_bytes(),
        compile("positional.ini", &positional).rules.to_bytes()
    );
    let overridden = compile_layers(&[
        IniLayer {
            name: "base.ini",
            text: definitions,
        },
        IniLayer {
            name: "mod.ini",
            text: "[Preset:ModCounter]\nDefault.Start=4\n",
        },
    ])
    .unwrap();
    assert_eq!(
        overridden.rules.to_bytes(),
        compile("manual.ini", &expanded.replace("Initial=2", "Initial=4"))
            .rules
            .to_bytes()
    );
    for call in [
        "ModCounter(0)",
        "ModCounter(7,Start=2,Start=3)",
        "ModCounter(7,3,4)",
        "ModCounter(7,Unknown=2)",
    ] {
        let text = definitions.replace("ModCounter(7)", call);
        assert!(
            compile_layers(&[IniLayer {
                name: "bad-mod.ini",
                text: &text
            }])
            .is_err(),
            "{call}"
        );
    }
}

#[test]
fn preset_creates_a_named_slot_and_rules_reject_visual_color() {
    let white = "[Entity:E]\n@Preset=StandardShield(300,BarColor=White)\n";
    let compiled = compile("white.ini", white);
    assert_eq!(id(&compiled, RuleKind::UiSlot, "StatusBar_White"), 0);
    let direct = "[UiSlot:Purple]\nColor=Purple\n";
    assert!(
        compile_layers(&[IniLayer {
            name: "bad-slot.ini",
            text: direct
        }])
        .is_err()
    );
}

#[test]
fn harvesting_fixture_has_an_explicit_track_locomotor() {
    let compiled = compile(FIXTURES[1].0, FIXTURES[1].1);
    let harvester = &compiled.rules.entities[id(&compiled, RuleKind::Entity, "HARV_EX")];
    let locomotor = harvester.locomotor.expect("harvester locomotor");
    assert_eq!(
        compiled.rules.locomotors[locomotor.0 as usize].mode,
        Some(engine_schema::LocomotorMode::Ground)
    );
}
