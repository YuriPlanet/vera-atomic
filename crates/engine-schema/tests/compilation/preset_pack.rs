// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    IniLayer,
    vrules::{
        compile_preset_library, compile_with_preset_packs, export_preset_pack, read_preset_pack,
    },
};

const LIBRARY: &str = r#"
; confidential author comment
[Preset:Pulse]
Arguments=Amount
Required=Amount
Positional=Amount
Type.Amount=Int
Min.Amount=1
Templates=HiddenCounterTemplate,HiddenEventTemplate
Bindings=HiddenCounterBinding,HiddenEventBinding
[PresetCompat:HiddenCompat]
Preset=Pulse
Map.Amount=Pulse.Amount
[PresetSection:HiddenCounterTemplate]
Kind=Counter
Name=${Entity}_HiddenCounter
Scope=Entity
Min=0
Max=${Amount}
Initial=0
[PresetSection:HiddenEventTemplate]
Kind=Event
Name=${Entity}_HiddenSignal
Event=OnCustomSignal(@Private(${Entity}_HiddenSignal))
Effect=Eff_AddCounter(Self,@Private(${Entity}_HiddenCounter),1)
[PresetBinding:HiddenCounterBinding]
Select=Self
Field=Counters
Value=${Entity}_HiddenCounter
Mode=Append
[PresetBinding:HiddenEventBinding]
Select=Self
Field=Events
Value=${Entity}_HiddenSignal
Mode=Append
"#;

fn layer<'a>(name: &'a str, text: &'a str) -> IniLayer<'a> {
    IniLayer { name, text }
}

#[test]
fn anonymous_library_roundtrips_and_keeps_consumer_locations() {
    let pack = compile_preset_library(&[layer("private-path.ini", LIBRARY)]).unwrap();
    let bytes = export_preset_pack(&pack).unwrap();
    for secret in [
        "private-path.ini",
        "confidential author comment",
        "HiddenCounterTemplate",
        "HiddenEventTemplate",
        "HiddenCounterBinding",
        "HiddenSignal",
        "HiddenCounter",
    ] {
        assert!(
            !bytes
                .windows(secret.len())
                .any(|window| window == secret.as_bytes()),
            "leaked {secret}"
        );
    }
    let reloaded = read_preset_pack(&bytes).unwrap();
    let input = "[Entity:Unit]\n@Preset=Pulse(3)\n";
    let a = compile_with_preset_packs(&[pack], &[layer("mod.ini", input)]).unwrap();
    let b = compile_with_preset_packs(std::slice::from_ref(&reloaded), &[layer("mod.ini", input)])
        .unwrap();
    assert_eq!(a.rules.to_bytes(), b.rules.to_bytes());
    assert!(
        b.symbols
            .iter()
            .all(|symbol| !symbol.name.contains("Hidden"))
    );
    assert!(
        b.symbols
            .iter()
            .filter(|s| s.name.starts_with("__Vrp"))
            .all(|s| !s.externally_bindable)
    );
    let error = compile_with_preset_packs(
        &[reloaded],
        &[layer("mod.ini", "[Entity:Unit]\n@Preset=Pulse(0)\n")],
    )
    .unwrap_err();
    assert!(error.iter().any(|diagnostic| diagnostic.source == "mod.ini"
        && diagnostic.line == 2
        && diagnostic.message.contains("Amount")));
}

#[test]
fn multiple_libraries_have_independent_private_namespaces() {
    let other = LIBRARY
        .replace("Preset:Pulse", "Preset:OtherPulse")
        .replace("Preset=Pulse", "Preset=OtherPulse");
    let first = compile_preset_library(&[layer("first.ini", LIBRARY)]).unwrap();
    let second = compile_preset_library(&[layer("second.ini", &other)]).unwrap();
    let input = "[Entity:One]\n@Preset=Pulse(3)\n[Entity:Two]\n@Preset=OtherPulse(5)\n";
    assert!(
        compile_with_preset_packs(&[first.clone(), second], &[layer("mod.ini", input)]).is_err()
    );
    let other = other.replace("Pulse.Amount", "Other.Amount");
    let second = compile_preset_library(&[layer("second.ini", &other)]).unwrap();
    let result = compile_with_preset_packs(&[first, second], &[layer("mod.ini", input)]).unwrap();
    assert!(result.symbols.iter().any(|s| s.name.starts_with("__Vrp0_")));
    assert!(result.symbols.iter().any(|s| s.name.starts_with("__Vrp1_")));
}

#[test]
fn ambiguous_language_token_is_rejected_at_authored_location() {
    let text = "[Tag:Enemy]\n[Preset:Demo]\nArguments=X\nDefault.X=(Enemy,Other)\n";
    let errors = compile_preset_library(&[layer("authored.ini", text)]).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.source == "authored.ini" && e.line == 4 && e.message.contains("ambiguous"))
    );
}

#[test]
fn private_name_cannot_shadow_a_public_preset_call() {
    let text = "[Preset:Shared]\n[PresetBinding:Shared]\nSelect=Self\nField=Tags\nValue=Example\n";
    let errors = compile_preset_library(&[layer("private.ini", text)]).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.source == "private.ini" && e.message.contains("public preset name"))
    );
}

#[test]
fn default_reference_to_private_shared_section_stays_bound() {
    let text = "[Counter:SecretSharedCounter]\nScope=Entity\nMin=0\nMax=9\nInitial=2\n\
[Preset:UseShared]\nArguments=CounterName\nDefault.CounterName=SecretSharedCounter\nBindings=SecretBinding\n\
[PresetBinding:SecretBinding]\nSelect=Self\nField=Counters\nValue=${CounterName}\n";
    let pack = compile_preset_library(&[layer("private.ini", text)]).unwrap();
    let bytes = export_preset_pack(&pack).unwrap();
    assert!(
        !bytes
            .windows("SecretSharedCounter".len())
            .any(|w| w == b"SecretSharedCounter")
    );
    let input = "[Entity:Unit]\n@Preset=UseShared()\n";
    let a = compile_with_preset_packs(&[pack], &[layer("mod.ini", input)]).unwrap();
    let b = compile_with_preset_packs(
        &[read_preset_pack(&bytes).unwrap()],
        &[layer("mod.ini", input)],
    )
    .unwrap();
    assert_eq!(a.rules.to_bytes(), b.rules.to_bytes());
    assert_eq!(a.rules.templates()[0].counters.len(), 1);
}

#[test]
fn explicitly_public_shared_tag_can_be_used_by_mod_entities() {
    let text = "[Preset:Mark]\nTemplates=HiddenMarkTemplate\n\
[PresetSection:HiddenMarkTemplate]\nKind=Tag\nName=SharedMark\nEnsure=yes\nPublicName=yes\n";
    let pack = compile_preset_library(&[layer("private.ini", text)]).unwrap();
    let bytes = export_preset_pack(&pack).unwrap();
    let input = "[Entity:Owner]\n@Preset=Mark()\n[Entity:Target]\nTags=SharedMark\n";
    let result = compile_with_preset_packs(
        &[read_preset_pack(&bytes).unwrap()],
        &[layer("mod.ini", input)],
    )
    .unwrap();
    assert!(result.symbols.tag("SharedMark").is_some());
    assert!(
        result
            .symbols
            .iter()
            .any(|s| s.name == "SharedMark" && s.externally_bindable)
    );
    for invalid in [
        text.replace("Kind=Tag", "Kind=Counter"),
        text.replace("Ensure=yes", "Ensure=no"),
    ] {
        let errors = compile_preset_library(&[layer("private.ini", &invalid)]).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| error.source == "private.ini" && error.message.contains("PublicName"))
        );
    }
}

#[test]
fn same_spelling_as_an_enum_is_only_rewritten_in_reference_position() {
    let library = "[Tag:Horizontal]\n[Preset:Drive]\nTemplates=MotorTemplate\nBindings=MotorBinding,TagBinding\n\
[PresetSection:MotorTemplate]\nKind=Locomotor\nName=${Entity}_Motor\nMode=Ballistic\nInitialAim=Horizontal\n\
[PresetBinding:MotorBinding]\nSelect=Self\nField=Locomotor\nValue=${Entity}_Motor\n\
[PresetBinding:TagBinding]\nSelect=Self\nField=Tags\nValue=Horizontal\n";
    let pack = compile_preset_library(&[layer("private.ini", library)]).unwrap();
    let bytes = export_preset_pack(&pack).unwrap();
    let result = compile_with_preset_packs(
        &[read_preset_pack(&bytes).unwrap()],
        &[layer("mod.ini", "[Entity:Unit]\n@Preset=Drive()\n")],
    )
    .unwrap();
    assert_eq!(
        result.rules.locomotors[0]
            .vector_motion
            .as_ref()
            .unwrap()
            .initial_aim,
        engine_schema::InitialAim::Horizontal
    );
    assert!(
        result
            .symbols
            .iter()
            .any(|s| s.kind == engine_schema::RuleKind::Tag && s.private_to_preset_pack)
    );
}

#[test]
fn default_used_as_a_literal_is_not_rewritten_as_a_same_named_tag() {
    let library = "[Tag:Horizontal]\n[Preset:Aim]\nHostKinds=Locomotor\nArguments=A\nDefault.A=Horizontal\nBindings=PrivateAim\n\
[PresetBinding:PrivateAim]\nSelect=Self\nField=InitialAim\nValue=${A}\n";
    let pack = compile_preset_library(&[layer("private.ini", library)]).unwrap();
    let rules = "[Locomotor:Motor]\nMode=Ballistic\n@Preset=Aim()\n";
    let result = compile_with_preset_packs(&[pack], &[layer("mod.ini", rules)]).unwrap();
    assert_eq!(
        result.rules.locomotors[0]
            .vector_motion
            .as_ref()
            .unwrap()
            .initial_aim,
        engine_schema::InitialAim::Horizontal
    );
}

#[test]
fn spaced_damage_options_resolve_private_warhead() {
    let library = "[Warhead:HiddenWarhead]\n[Preset:Blast]\nHostKinds=Effect\nBindings=HiddenBinding\n\
[PresetBinding:HiddenBinding]\nSelect=Self\nField=Op\nMode=Default\nValue=Eff_DealDamage(Target,10, Warhead = HiddenWarhead, Source = Self)\n";
    let pack = compile_preset_library(&[layer("library.ini", library)]).unwrap();
    let bytes = export_preset_pack(&pack).unwrap();
    assert!(
        !bytes
            .windows("HiddenWarhead".len())
            .any(|w| w == b"HiddenWarhead")
    );
    let result = compile_with_preset_packs(
        &[read_preset_pack(&bytes).unwrap()],
        &[layer("mod.ini", "[Effect:Impact]\n@Preset=Blast()\n")],
    )
    .unwrap();
    let direct = engine_schema::compile_ini("direct.ini", "[Warhead:Direct]\n[Effect:Impact]\nOp=Eff_DealDamage(Target,10,Warhead=Direct,Source=Self)\n").unwrap();
    assert_eq!(result.rules.to_bytes(), direct.rules.to_bytes());
}

#[test]
fn pure_parameter_generated_ensure_tag_remains_private() {
    let library = "[Preset:MakeTag]\nArguments=Name\nRequired=Name\nTemplates=HiddenTemplate\n\
[PresetSection:HiddenTemplate]\nKind=Tag\nName=${Name}\nEnsure=yes\n";
    let pack = compile_preset_library(&[layer("private.ini", library)]).unwrap();
    let bytes = export_preset_pack(&pack).unwrap();
    let result = compile_with_preset_packs(
        &[read_preset_pack(&bytes).unwrap()],
        &[layer(
            "mod.ini",
            "[Entity:Owner]\n@Preset=MakeTag(Name=ChosenByAuthor)\n",
        )],
    )
    .unwrap();
    assert!(
        result
            .symbols
            .iter()
            .any(|s| s.kind == engine_schema::RuleKind::Tag
                && s.name == "ChosenByAuthor"
                && s.private_to_preset_pack
                && !s.externally_bindable)
    );
}

#[test]
fn multiple_dynamic_name_boundaries_are_rejected_at_the_library_line() {
    let library = "[Preset:Multi]\nArguments=A,B\nTemplates=Part\n[PresetSection:Part]\nKind=Tag\nName=${A}_Private_${B}\n";
    let errors = compile_preset_library(&[layer("private.ini", library)]).unwrap_err();
    assert!(errors.iter().any(|e| e.source == "private.ini"
        && e.line == 6
        && e.message.contains("variable boundaries")));
}

#[test]
fn caller_named_templates_check_actual_collisions_after_mounting() {
    let library = r#"
[Preset:Ledger]
Arguments=Ore,Gem
Required=Ore,Gem
Templates=First,Second
[PresetSection:First]
Kind=Counter
Name=${Ore}
Scope=Entity
Min=0
Max=10
Initial=0
[PresetSection:Second]
Kind=Counter
Name=${Gem}
Scope=Entity
Min=0
Max=20
Initial=0
"#;
    let source = layer("library.ini", library);
    let pack = compile_preset_library(&[source]).unwrap();
    let pack = read_preset_pack(&export_preset_pack(&pack).unwrap()).unwrap();
    for gem in ["Gems", "Ore"] {
        let text = format!("[Entity:Truck]\n@Preset=Ledger(Ore=Ore,Gem={gem})\n");
        let plain = engine_schema::compile_layers(&[
            layer("library.ini", library),
            layer("mod.ini", &text),
        ]);
        let mounted =
            compile_with_preset_packs(std::slice::from_ref(&pack), &[layer("mod.ini", &text)]);
        if gem == "Ore" {
            for failure in [plain, mounted] {
                assert!(
                    failure
                        .err()
                        .unwrap()
                        .iter()
                        .any(|e| e.message.contains("already exists"))
                );
            }
        } else {
            assert_eq!(
                plain.unwrap().rules.to_bytes(),
                mounted.unwrap().rules.to_bytes()
            );
        }
    }
}

#[test]
fn caller_names_cannot_alias_anonymized_templates() {
    let library = "[Preset:Multi]\nTemplates=First,Second\n[PresetSection:First]\nKind=Event\nName=${Entity}\n[PresetSection:Second]\nKind=Event\nName=Prefix_${Entity}\n";
    assert!(
        compile_preset_library(&[layer("mixed.ini", library)])
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("may collide"))
    );
}

#[test]
fn overlapping_single_variable_templates_are_rejected() {
    let library = "[Preset:Multi]\nTemplates=First,Second\n[PresetSection:First]\nKind=Tag\nName=${Entity}_X\n[PresetSection:Second]\nKind=Tag\nName=A_${Entity}\n";
    let errors = compile_preset_library(&[layer("private.ini", library)]).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.source == "private.ini" && e.message.contains("may collide"))
    );
}

#[test]
fn invalid_library_metadata_reports_the_original_author_location() {
    for text in [
        "[Preset:Bad]\nTemplates=Template\n[PresetSection:Template]\nName=Private\n",
        "[Preset:Bad]\nArguments=A,A\n",
        "[Preset:Bad]\nArguments=A\n[PresetCompat:Map]\nPreset=Bad\nMap.Unknown=Old\n",
    ] {
        let errors = compile_preset_library(&[layer("authored-library.ini", text)]).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.source == "authored-library.ini" && e.line > 0)
        );
    }
}

#[test]
fn built_in_example_families_can_be_packaged_with_explicit_private_references() {
    // These are engine-owned examples; the transformation represents the
    // annotations a library author adds at expression reference positions.
    let input = include_str!("../../src/rule_compiler/presets.ini");
    let public = [
        "Interceptable",
        "AtomicCrusher",
        "AtomicCrushable",
        "StatusBar_${BarColor}",
    ];
    let mut private: Vec<&str> = input
        .lines()
        .filter_map(|line| line.strip_prefix("Name="))
        .filter(|name| !public.contains(name))
        .collect();
    private.sort_by_key(|name| std::cmp::Reverse(name.len()));
    let mut authored = String::new();
    for line in input.lines() {
        let Some((key, value)) = line.split_once('=') else {
            authored.push_str(line);
            authored.push('\n');
            continue;
        };
        if key == "Name" {
            authored.push_str(line);
            authored.push('\n');
            if public.contains(&value) {
                authored.push_str("PublicName=yes\n");
            }
            continue;
        }
        if ![
            "Event",
            "Effect",
            "Condition",
            "Op",
            "Expr",
            "Source",
            "Value",
            "Pulse",
        ]
        .contains(&key)
        {
            authored.push_str(line);
            authored.push('\n');
            continue;
        }
        authored.push_str(key);
        authored.push('=');
        let mut rest = value;
        while !rest.is_empty() {
            if let Some(name) = private.iter().find(|name| rest.starts_with(**name)) {
                authored.push_str("@Private(");
                authored.push_str(name);
                authored.push(')');
                rest = &rest[name.len()..];
            } else {
                let character = rest.chars().next().unwrap();
                authored.push(character);
                rest = &rest[character.len_utf8()..];
            }
        }
        authored.push('\n');
    }
    let pack = compile_preset_library(&[layer(
        "authored-examples.ini",
        &without_builtin_aliases(&authored),
    )])
    .unwrap();
    let rules = "[Entity:Shielded]\n@Preset=StandardShield(Max=100),PointDefense(Range=4),Crush()\n\
[Effect:Blast]\n@Preset=Splash(Radius=4,Damage=25)\n";
    compile_with_preset_packs(
        &[read_preset_pack(&export_preset_pack(&pack).unwrap()).unwrap()],
        &[layer("mod.ini", rules)],
    )
    .unwrap();
}

#[test]
fn built_in_templates_resolve_unambiguous_nested_references() {
    let text = include_str!("../../src/rule_compiler/presets.ini")
        .replace("\r\n", "\n")
        .replace(
            "Name=Interceptable\n",
            "Name=Interceptable\nPublicName=yes\n",
        )
        .replace(
            "Name=AtomicCrusher\n",
            "Name=AtomicCrusher\nPublicName=yes\n",
        )
        .replace(
            "Name=AtomicCrushable\n",
            "Name=AtomicCrushable\nPublicName=yes\n",
        )
        .replace(
            "Name=StatusBar_${BarColor}\n",
            "Name=StatusBar_${BarColor}\nPublicName=yes\n",
        );
    let pack =
        compile_preset_library(&[layer("examples.ini", &without_builtin_aliases(&text))]).unwrap();
    let rules = "[Entity:Shielded]\n@Preset=StandardShield(Max=100),PointDefense(Range=4),Crush()\n[Effect:Blast]\n@Preset=Splash(Radius=4,Damage=25)\n";
    compile_with_preset_packs(
        &[read_preset_pack(&export_preset_pack(&pack).unwrap()).unwrap()],
        &[layer("mod.ini", rules)],
    )
    .unwrap();
}

// The host already supplies the built-in bare keys. Mount only the explicit templates.
fn without_builtin_aliases(text: &str) -> String {
    let mut keep = true;
    text.lines()
        .filter(|line| {
            if line.starts_with('[') {
                keep = !line.starts_with("[PresetCompat:");
            }
            keep
        })
        .collect::<Vec<_>>()
        .join("\n")
}
