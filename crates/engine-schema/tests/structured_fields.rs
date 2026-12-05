// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    ActorSelector, ConditionOp, EffectOp, EventOp, IniLayer, RuleField, compile_layers,
    compile_layers_with_defaults,
};

const PRESET: &str = "\
[Preset:Cap]\nArguments=Max\nRequired=Max\nType.Max=Int\nMin.Max=1\nTemplates=Counter\n\
[PresetSection:Counter]\nKind=Counter\nName=${Entity}_Counter\nScope=House\nMin=0\nMax=${Max}\nInitial=0\n\
[PresetCompat:NativeCap]\nPreset=Cap\nMap.Max=NativeMax\n";

fn field<'a>(key: &'a str, value: &'a str, line: usize) -> RuleField<'a> {
    RuleField {
        kind: "Entity",
        name: "Unit",
        key,
        value,
        source: "retail-rules.ini",
        line,
    }
}

fn layer<'a>(name: &'a str, text: &'a str) -> IniLayer<'a> {
    IniLayer { name, text }
}

#[test]
fn authored_fields_override_defaults_before_preset_expansion() {
    let defaults = [
        field("Footprint", "Rect(2,2)", 7),
        field("NativeMax", "5", 8),
    ];
    let result = compile_layers_with_defaults(
        &defaults,
        &[
            layer("presets.ini", PRESET),
            layer(
                "authored.ini",
                "[Entity:Unit]\nFootprint=Rect(1,1)\nNativeMax=9\n",
            ),
        ],
    )
    .unwrap();
    assert_eq!(result.rules.entities[0].footprint, [(0, 0)]);
    assert_eq!(result.rules.counters[0].max, 9);
    let defaults_only =
        compile_layers_with_defaults(&defaults, &[layer("presets.ini", PRESET)]).unwrap();
    assert_eq!(defaults_only.rules.entities[0].footprint.len(), 4);
    assert_eq!(defaults_only.rules.counters[0].max, 5);
}

#[test]
fn structured_errors_retain_winning_source_and_line() {
    let invalid = [field("Locomotor", "Missing", 42)];
    let errors = compile_layers_with_defaults(&invalid, &[]).unwrap_err();
    assert!(errors.iter().any(|e| e.source == "retail-rules.ini"
        && e.section == "Entity:Unit"
        && e.line == 42
        && e.message.contains("unknown locomotor")));
    let duplicate = [
        field("Footprint", "Rect(1,1)", 1),
        field("Footprint", "Rect(2,2)", 2),
    ];
    assert!(
        compile_layers_with_defaults(&duplicate, &[])
            .unwrap_err()
            .iter()
            .any(|e| e.line == 2 && e.message.contains("duplicate structured"))
    );
    let overridden = compile_layers_with_defaults(
        &invalid,
        &[layer(
            "authored.ini",
            "[Locomotor:Valid]\nMode=GroundTrack\nSpeed=1\n[Entity:Unit]\nLocomotor=Valid\n",
        )],
    );
    assert!(overridden.is_ok());
}

#[test]
fn compatible_parameters_preserve_their_own_diagnostic_sources() {
    let preset = "\
[Preset:Pair]\nArguments=Max,Initial\nRequired=Max,Initial\nType.Max=Int\nType.Initial=Int\nTemplates=PairCounter\n\
[PresetSection:PairCounter]\nKind=Counter\nName=${Entity}_Pair\nScope=House\nMin=0\nMax=${Max}\nInitial=${Initial}\n\
[PresetCompat:PairCompat]\nPreset=Pair\nMap.Max=NativeMax\nMap.Initial=NativeInitial\n";
    let defaults = [
        field("NativeMax", "10", 11),
        field("NativeInitial", "bad", 19),
    ];
    let errors =
        compile_layers_with_defaults(&defaults, &[layer("preset.ini", preset)]).unwrap_err();
    assert!(errors.iter().any(|error| error.source == "retail-rules.ini"
        && error.line == 19
        && error.message.contains("invalid integer argument Initial")));
    let corrected = [
        field("NativeMax", "10", 11),
        field("NativeInitial", "1", 19),
    ];
    let errors = compile_layers_with_defaults(
        &corrected,
        &[
            layer("preset.ini", preset),
            layer("author.ini", "[Entity:Unit]\nNativeMax=bad\n"),
        ],
    )
    .unwrap_err();
    assert!(errors.iter().any(|error| error.source == "author.ini"
        && error.line == 2
        && error.message.contains("invalid integer argument Max")));
}

#[test]
fn generated_field_reference_diagnostic_retains_argument_source() {
    let preset = "\
[Preset:Move]\nArguments=Drive\nRequired=Drive\nTemplates=Clone\n\
[PresetSection:Clone]\nKind=Entity\nName=${Entity}_Clone\nLocomotor=${Drive}\n\
[PresetCompat:MoveCompat]\nPreset=Move\nMap.Drive=NativeDrive\n";
    let defaults = [field("NativeDrive", "Missing", 33)];
    let errors =
        compile_layers_with_defaults(&defaults, &[layer("preset.ini", preset)]).unwrap_err();
    assert!(errors.iter().any(|error| error.source == "retail-rules.ini"
        && error.line == 33
        && error.message.contains("unknown locomotor")));
}

#[test]
fn explicit_preset_and_compat_resolve_by_input_priority() {
    let defaults = [field("NativeMax", "5", 3)];
    let authored_call = compile_layers_with_defaults(
        &defaults,
        &[
            layer("preset.ini", PRESET),
            layer("author.ini", "[Entity:Unit]\n@Preset=Cap(Max=8)\n"),
        ],
    )
    .unwrap();
    assert_eq!(authored_call.rules.counters[0].max, 8);
    let default_call = [field("@Preset", "Cap(Max=8)", 3)];
    let authored_compat = compile_layers_with_defaults(
        &default_call,
        &[
            layer("preset.ini", PRESET),
            layer("author.ini", "[Entity:Unit]\nNativeMax=9\n"),
        ],
    )
    .unwrap();
    assert_eq!(authored_compat.rules.counters[0].max, 9);
    let same_default = [
        field("@Preset", "Cap(Max=8)", 1),
        field("NativeMax", "5", 2),
    ];
    assert!(compile_layers_with_defaults(&same_default, &[layer("preset.ini", PRESET)]).is_err());
    let both_authored = "[Entity:Unit]\n@Preset=Cap(Max=8)\nNativeMax=9\n";
    assert!(
        compile_layers_with_defaults(
            &defaults,
            &[
                layer("preset.ini", PRESET),
                layer("author.ini", both_authored)
            ]
        )
        .is_err()
    );
}

#[test]
fn authored_cross_layer_preset_conflict_still_errors() {
    let a = "[Entity:Unit]\nNativeMax=5\n";
    let b = "[Entity:Unit]\n@Preset=Cap(Max=9)\n";
    let layers = [
        layer("preset.ini", PRESET),
        layer("first.ini", a),
        layer("last.ini", b),
    ];
    assert!(compile_layers(&layers).is_err());
    assert!(compile_layers_with_defaults(&[], &layers).is_err());
}

#[test]
fn preset_auto_name_tag_wins_over_structured_default_but_not_authored_field() {
    let binding = "\
[Preset:Switch]\nArguments=Value\nRequired=Value\nPositional=Value\nType.Value=Bool\nBindings=Set\n\
[PresetBinding:Set]\nSelect=Self\nField=AutoNameTag\nValue=${Value}\n";
    let ensured = "\
[Preset:Switch]\nArguments=Value\nRequired=Value\nPositional=Value\nType.Value=Bool\nTemplates=EntityDefaults\n\
[PresetSection:EntityDefaults]\nKind=Entity\nName=${Entity}\nEnsure=yes\nAutoNameTag=${Value}\n";
    for preset in [binding, ensured] {
        let defaults = [field("AutoNameTag", "no", 4)];
        let author = "[Entity:Unit]\n@Preset=Switch(yes),Switch(no)\n";
        let c = compile_layers_with_defaults(
            &defaults,
            &[layer("preset.ini", preset), layer("author.ini", author)],
        )
        .unwrap();
        assert!(
            c.rules.entities[0]
                .tags
                .contains(&c.symbols.tag("Unit").unwrap())
        );
        let explicit = "[Entity:Unit]\n@Preset=Switch(yes)\nAutoNameTag=no\n";
        let c = compile_layers_with_defaults(
            &defaults,
            &[layer("preset.ini", preset), layer("author.ini", explicit)],
        )
        .unwrap();
        assert!(
            !c.rules.entities[0]
                .tags
                .contains(&c.symbols.tag("Unit").unwrap())
        );
    }
}

#[test]
fn owner_change_event_and_house_selectors_compile() {
    let ini = "[Tag:Passive]\n[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=0\n[Entity:E]\nEvents=Changed\n[Event:Changed]\nEvent=OnOwnerChanged\nCondition=Cond_HasTag(PreviousOwner,Passive,true)\nEffect=Eff_AddCounter(NewOwner,Money,1)\n";
    let compiled = compile_layers(&[layer("owner.ini", ini)]).unwrap();
    let event = &compiled.rules.events[0];
    assert_eq!(event.event, EventOp::OwnerChanged);
    assert!(matches!(
        event.conditions[0],
        ConditionOp::HasTag {
            actor: ActorSelector::PreviousOwner,
            ..
        }
    ));
    assert!(matches!(
        event.effects[0],
        EffectOp::AddCounter {
            actor: ActorSelector::NewOwner,
            ..
        }
    ));
}
