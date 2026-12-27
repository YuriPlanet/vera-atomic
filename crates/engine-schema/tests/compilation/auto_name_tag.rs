// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{Compilation, IniLayer, RuleKind, compile_ini, compile_layers};

fn compile(text: &str) -> Compilation {
    compile_ini("test.ini", text).unwrap()
}

fn has_name_tag(c: &Compilation, name: &str) -> bool {
    let template = c.symbols.template(name).unwrap().0 as usize;
    c.rules.entities[template]
        .tags
        .contains(&c.symbols.tag(name).unwrap())
}

#[test]
fn defaults_and_entity_overrides_only_change_initial_tags() {
    for (global, local, expected) in [
        ("", "", true),
        ("yes", "", true),
        ("no", "", false),
        ("yes", "no", false),
        ("no", "yes", true),
    ] {
        let global = if global.is_empty() {
            String::new()
        } else {
            format!("[EntityDefaults]\nAutoNameTag={global}\n")
        };
        let local = if local.is_empty() {
            String::new()
        } else {
            format!("AutoNameTag={local}\n")
        };
        let input = format!("{global}[Tag:Other]\n[Entity:A]\n{local}[Entity:Z]\n");
        let c = compile(&input);
        assert_eq!(has_name_tag(&c, "A"), expected, "{input}");
        assert_eq!(c.symbols.tag("A").unwrap().0, 0);
        assert_eq!(c.symbols.tag("Other").unwrap().0, 1);
        assert_eq!(c.symbols.tag("Z").unwrap().0, 2);
    }
    let manual = compile("[Entity:A]\nAutoNameTag=no\nTags=A\n");
    assert!(has_name_tag(&manual, "A"));
    assert_eq!(manual.rules.entities[0].tags.len(), 1);
}

#[test]
fn global_and_entity_keys_merge_across_layers() {
    let layers = [
        IniLayer {
            name: "base",
            text: "[EntityDefaults]\nAutoNameTag=yes\n[Entity:A]\nAutoNameTag=yes\n[Entity:B]\n[Entity:C]\nAutoNameTag=no\n",
        },
        IniLayer {
            name: "mod",
            text: "[EntityDefaults]\nAutoNameTag=no\n[Entity:A]\nAutoNameTag=no\n[Entity:C]\nAutoNameTag=yes\n",
        },
    ];
    let c = compile_layers(&layers).unwrap();
    assert!(!has_name_tag(&c, "A"));
    assert!(!has_name_tag(&c, "B"));
    assert!(has_name_tag(&c, "C"));
    let reverse = compile_layers(&[
        IniLayer {
            name: "base",
            text: "[EntityDefaults]\nAutoNameTag=no\n[Entity:A]\n",
        },
        IniLayer {
            name: "mod",
            text: "[EntityDefaults]\nAutoNameTag=yes\n",
        },
    ])
    .unwrap();
    assert!(has_name_tag(&reverse, "A"));
}

#[test]
fn explicit_entity_overrides_preset_then_global() {
    let ini = "[Preset:Switch]\nArguments=Value\nPositional=Value\nRequired=Value\nType.Value=Bool\nBindings=Set\n\
[PresetBinding:Set]\nSelect=Self\nField=AutoNameTag\nValue=${Value}\n\
[EntityDefaults]\nAutoNameTag=no\n\
[Entity:PresetOn]\n@Preset=Switch(yes)\n\
[Entity:ExplicitOff]\n@Preset=Switch(yes)\nAutoNameTag=no\n\
[Entity:ExplicitOn]\n@Preset=Switch(no)\nAutoNameTag=yes\n\
[Entity:PresetOff]\n@Preset=Switch(no)\n";
    let c = compile(ini);
    for (name, enabled) in [
        ("PresetOn", true),
        ("ExplicitOff", false),
        ("ExplicitOn", true),
        ("PresetOff", false),
    ] {
        assert_eq!(has_name_tag(&c, name), enabled, "{name}");
    }
    let global_yes = ini.replace(
        "[EntityDefaults]\nAutoNameTag=no",
        "[EntityDefaults]\nAutoNameTag=yes",
    );
    assert!(!has_name_tag(&compile(&global_yes), "PresetOff"));
}

#[test]
fn ensured_entity_section_supplies_default_without_overriding_explicit_key() {
    let ini = "[Preset:Switch]\nArguments=Value\nPositional=Value\nRequired=Value\nType.Value=Bool\nTemplates=EntityDefaults\n\
[PresetSection:EntityDefaults]\nKind=Entity\nName=${Entity}\nEnsure=yes\nAutoNameTag=${Value}\n\
[EntityDefaults]\nAutoNameTag=no\n\
[Entity:DefaultOn]\n@Preset=Switch(yes)\n\
[Entity:ExplicitOff]\n@Preset=Switch(yes)\nAutoNameTag=no\n\
[Entity:ExplicitOn]\n@Preset=Switch(no)\nAutoNameTag=yes\n\
[Entity:DefaultOff]\n@Preset=Switch(no)\n";
    let c = compile(ini);
    for (name, expected) in [
        ("DefaultOn", true),
        ("ExplicitOff", false),
        ("ExplicitOn", true),
        ("DefaultOff", false),
    ] {
        assert_eq!(has_name_tag(&c, name), expected, "{name}");
    }
    let global_yes = ini.replace(
        "[EntityDefaults]\nAutoNameTag=no",
        "[EntityDefaults]\nAutoNameTag=yes",
    );
    assert!(!has_name_tag(&compile(&global_yes), "DefaultOff"));

    let no_ensure = ini.replace("Ensure=yes", "Ensure=no");
    assert!(compile_ini("collision.ini", &no_ensure).is_err());
    let mismatch = ini.replace(
        "Ensure=yes\nAutoNameTag=${Value}",
        "Ensure=yes\nTags=Marker\nAutoNameTag=${Value}",
    ) + "\n[Tag:Marker]\n";
    assert!(compile_ini("mismatch.ini", &mismatch).is_err());
}

#[test]
fn conflicting_bindings_fail_and_tag_selection_is_compile_time() {
    let ini = "[Preset:On]\nBindings=SetOn\n[Preset:Off]\nBindings=SetOff\n\
[Preset:Select]\nBindings=Mark\n\
[PresetBinding:SetOn]\nSelect=Self\nField=AutoNameTag\nValue=yes\n\
[PresetBinding:SetOff]\nSelect=Self\nField=AutoNameTag\nValue=no\n\
[PresetBinding:Mark]\nSelect=Tag:Target\nField=Tags\nValue=Marker\n\
[Tag:Marker]\n[Entity:Host]\n@Preset=Select()\n\
[Entity:Target]\nAutoNameTag=no\n\
[Entity:FirstOn]\n@Preset=On(),Off()\n\
[Entity:FirstOff]\n@Preset=Off(),On()\n";
    assert!(compile_ini("conflict", ini).is_err());
    let c = compile(
        &ini.replace("[Entity:FirstOn]", "[Entity:FirstOn]\nAutoNameTag=yes")
            .replace("[Entity:FirstOff]", "[Entity:FirstOff]\nAutoNameTag=no"),
    );
    assert!(has_name_tag(&c, "FirstOn"));
    assert!(!has_name_tag(&c, "FirstOff"));
    assert!(!has_name_tag(&c, "Target"));
    let target = c.symbols.template("Target").unwrap().0 as usize;
    assert!(
        c.rules.entities[target]
            .tags
            .contains(&c.symbols.tag("Marker").unwrap())
    );
}

#[test]
fn canonical_key_cannot_be_consumed_by_compat_mapping() {
    let ini = "[Preset:Switch]\nArguments=Value\nRequired=Value\nType.Value=Bool\n\
[PresetCompat:OldSwitch]\nPreset=Switch\nMap.Value=AutoNameTag\n\
[Entity:Host]\nAutoNameTag=no\n";
    let errors = compile_ini("reserved.ini", ini).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("AutoNameTag is reserved"))
    );
    assert!(compile_ini("unused.ini", &ini.replace("AutoNameTag=no", "")).is_err());
    let legacy = ini
        .replace("Map.Value=AutoNameTag", "Map.Value=OldSwitch")
        .replace("AutoNameTag=no", "OldSwitch=no\nAutoNameTag=yes");
    assert!(has_name_tag(&compile(&legacy), "Host"));
}

#[test]
fn invalid_values_unknown_defaults_and_conflicts_are_diagnostics() {
    for ini in [
        "[EntityDefaults]\nAutoNameTag=perhaps\n[Entity:A]\nAutoNameTag=yes\n",
        "[Entity:A]\nAutoNameTag=perhaps\n",
        "[EntityDefaults]\nUnknown=yes\n",
        "[EntityDefaults:Global]\nAutoNameTag=no\n",
        "[EntityDefaults]\nAutoNameTag=no\n[Tag:A]\n[Entity:A]\n",
        "[Entity:A]\nAutoNameTag=no\n[Tag:A]\n",
    ] {
        assert!(compile_ini("bad.ini", ini).is_err(), "{ini}");
    }
}

#[test]
fn omitted_switch_matches_explicit_yes_bytes_for_existing_fixtures() {
    for input in [
        include_str!("../fixtures/rule_compiler/01_weapons.ini"),
        include_str!("../fixtures/rule_compiler/02_harvesting.ini"),
        include_str!("../fixtures/rule_compiler/03_shield.ini"),
        include_str!("../fixtures/rule_compiler/04_chronosphere.ini"),
        include_str!("../fixtures/rule_compiler/05_factory.ini"),
        include_str!("../fixtures/rule_compiler/06_production_reward.ini"),
    ] {
        let legacy = compile(input);
        let explicit = compile(&format!("[EntityDefaults]\nAutoNameTag=yes\n{input}"));
        assert_eq!(legacy.rules.to_bytes(), explicit.rules.to_bytes());
        let tags = |c: &Compilation| {
            c.symbols
                .iter()
                .filter(|s| s.kind == RuleKind::Tag)
                .map(|s| (s.name.clone(), s.id))
                .collect::<Vec<_>>()
        };
        assert_eq!(tags(&legacy), tags(&explicit));
    }
}
