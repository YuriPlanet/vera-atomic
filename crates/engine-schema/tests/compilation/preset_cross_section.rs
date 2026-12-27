// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{IniLayer, compile_ini, compile_layers};

const DRIVE: &str = "\
[Preset:Drive]\nHostKinds=Locomotor\nArguments=Speed\nRequired=Speed\nPositional=Speed\nType.Speed=Fixed\nBindings=DriveMode,DriveSpeed\n\
[PresetBinding:DriveMode]\nSelect=Self\nField=Mode\nValue=Ground\n\
[PresetBinding:DriveSpeed]\nSelect=Self\nField=SpeedPerTick\nValue=${Speed}\n\
[PresetCompat:OldDrive]\nHostKinds=Locomotor\nPreset=Drive\nMap.Speed=OldSpeed\n";

#[test]
fn scalar_defaults_and_explicit_overrides_work_on_locomotors() {
    let preset = format!("{DRIVE}[Locomotor:Walk]\n@Preset=Drive(0.5)\n");
    let expanded = compile_ini("preset.ini", &preset).unwrap();
    let direct = compile_ini(
        "direct.ini",
        "[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=0.5\n",
    )
    .unwrap();
    assert_eq!(expanded.rules, direct.rules);
    let overridden = format!("{DRIVE}[Locomotor:Walk]\n@Preset=Drive(0.5)\nSpeedPerTick=0.25\n");
    let direct = compile_ini(
        "direct.ini",
        "[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=0.25\n",
    )
    .unwrap();
    assert_eq!(
        compile_ini("preset.ini", &overridden).unwrap().rules,
        direct.rules
    );
}

#[test]
fn ability_list_binding_appends_and_preserves_authored_order() {
    let text = "[Preset:AddEffect]\nHostKinds=Ability\nBindings=Add\n\
[PresetBinding:Add]\nSelect=Self\nField=Effects\nMode=Append\nValue=Second\n\
[Effect:First]\nOp=Eff_DestroyEntity(Self)\n[Effect:Second]\nOp=Eff_DestroyEntity(Target)\n\
[Ability:A]\nTriggerMode=Active\nEffects=First\n@Preset=AddEffect()\n";
    let direct = "[Effect:First]\nOp=Eff_DestroyEntity(Self)\n[Effect:Second]\nOp=Eff_DestroyEntity(Target)\n[Ability:A]\nTriggerMode=Active\nEffects=First,Second\n";
    assert_eq!(
        compile_ini("preset.ini", text).unwrap().rules,
        compile_ini("direct.ini", direct).unwrap().rules
    );
}

#[test]
fn section_identity_is_typed_and_generated_collisions_are_diagnosed() {
    let defs = "[Preset:Names]\nHostKinds=Ability,Effect\nTemplates=Generated\n\
[PresetSection:Generated]\nKind=ValueExpr\nName=${SectionKind}_${Section}_Value\nExpr=1\n";
    let input = format!(
        "{defs}[Ability:Shared]\nTriggerMode=Active\n@Preset=Names()\n[Effect:Shared]\nOp=Eff_DestroyEntity(Self)\n@Preset=Names()\n"
    );
    let compiled = compile_ini("names.ini", &input).unwrap();
    assert!(
        compiled
            .symbols
            .iter()
            .any(|s| s.kind == engine_schema::RuleKind::ValueExpr
                && s.name == "Ability_Shared_Value")
    );
    assert!(
        compiled.symbols.iter().any(
            |s| s.kind == engine_schema::RuleKind::ValueExpr && s.name == "Effect_Shared_Value"
        )
    );
    let collision = input.replace("${SectionKind}_${Section}_Value", "SharedValue");
    assert!(
        compile_ini("collision.ini", &collision)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("already exists"))
    );
    let wrong_host = input.replace("HostKinds=Ability,Effect", "HostKinds=Ability");
    assert!(
        compile_ini("host.ini", &wrong_host)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("cannot be applied to Effect"))
    );
    let reserved = input.replace(
        "HostKinds=Ability,Effect",
        "HostKinds=Ability,Effect\nArguments=Section",
    );
    assert!(compile_ini("reserved.ini", &reserved).is_err());
}

#[test]
fn generated_effect_cycles_are_reported() {
    let text = "[Preset:Cycle]\nHostKinds=Effect\nTemplates=Link\nBindings=Root\n\
[PresetSection:Link]\nKind=Effect\nName=${SectionKind}_${Section}_Link\nSet=${Section}\n\
[PresetBinding:Root]\nSelect=Self\nField=Set\nValue=${SectionKind}_${Section}_Link\n\
[Effect:Root]\n@Preset=Cycle()\n";
    assert!(
        compile_ini("cycle.ini", text)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("cycle"))
    );
}

#[test]
fn mixed_calls_fail_even_across_layers() {
    let run = |base, overlay| {
        compile_layers(&[
            IniLayer {
                name: "defs",
                text: DRIVE,
            },
            IniLayer {
                name: "same-name",
                text: base,
            },
            IniLayer {
                name: "same-name",
                text: overlay,
            },
        ])
    };
    let old = "[Locomotor:Walk]\nOldSpeed=0.25\n";
    let new = "[Locomotor:Walk]\n@Preset=Drive(0.5)\n";
    assert!(run(old, new).is_err());
    assert!(run(new, old).is_err());
    let same = "[Locomotor:Walk]\nOldSpeed=0.25\n@Preset=Drive(0.5)\n";
    let errors = run(same, "").unwrap_err();
    assert!(
        errors.iter().any(|e| e.source == "same-name"
            && e.line == 2
            && e.message.contains("cannot combine"))
    );
}

#[test]
fn bare_fields_merge_per_key() {
    let defs = "[Preset:Drive]\nHostKinds=Locomotor\nArguments=Speed,ModeValue\nRequired=Speed\nPositional=Speed\nType.Speed=Fixed\nDefault.ModeValue=Ground\nBindings=Speed,Mode\n\
[PresetBinding:Speed]\nSelect=Self\nField=SpeedPerTick\nValue=${Speed}\n\
[PresetBinding:Mode]\nSelect=Self\nField=Mode\nValue=${ModeValue}\n\
[PresetCompat:DriveCompat]\nHostKinds=Locomotor\nPreset=Drive\nMap.Speed=OldSpeed\nMap.ModeValue=OldMode\n";
    let layers = [
        IniLayer {
            name: "defs",
            text: defs,
        },
        IniLayer {
            name: "base",
            text: "[Locomotor:L]\nOldSpeed=0.25\n",
        },
        IniLayer {
            name: "middle",
            text: "[Locomotor:L]\nOldMode=Teleport\n",
        },
        IniLayer {
            name: "overlay",
            text: "[Locomotor:L]\nOldMode=Ground\n",
        },
    ];
    let actual = compile_layers(&layers).unwrap();
    let expected = compile_ini(
        "expected",
        "[Locomotor:L]\nMode=Ground\nSpeedPerTick=0.25\n",
    )
    .unwrap();
    assert_eq!(actual.rules, expected.rules);
    let mut conflict = layers;
    conflict[3].text = "[Locomotor:L]\nOldMode=Ground\n@Preset=Drive(0.25)\n";
    let errors = compile_layers(&conflict).unwrap_err();
    assert!(errors.iter().any(|error| error.source == "overlay"
        && error.line == 2
        && error.message.contains("cannot combine")));
}

#[test]
fn built_in_primary_is_before_secondary_in_both_mixed_orders() {
    let suffix = "[Ability:P]\nTriggerMode=Auto\n[Ability:S]\nTriggerMode=Auto\n";
    let direct = compile_ini("direct", &format!("[Entity:E]\nAbilities=P,S\n{suffix}")).unwrap();
    for config in [
        "Primary=P\nSecondary=S",
        "@Preset=Secondary(S),Primary(P)",
        "Secondary=S\n@Preset=Primary(P)",
        "Primary=P\n@Preset=Secondary(S)",
    ] {
        let text = format!("[Entity:E]\n{config}\n{suffix}");
        assert_eq!(
            compile_ini("mixed", &text).unwrap().rules,
            direct.rules,
            "{config}"
        );
    }
    let duplicate = format!("[Entity:E]\n@Preset=Primary(P),Secondary(P)\n{suffix}");
    assert!(compile_ini("duplicate", &duplicate).is_err());
}

#[test]
fn invalid_host_kinds_are_diagnosed_once_even_without_a_call() {
    for kinds in ["Locomotorr", "", "Entity,Entity", "Tag"] {
        for meta in ["Preset", "PresetCompat"] {
            let input = format!(
                "[{meta}:Invalid]\nHostKinds={kinds}\n[Entity:A]\n[Entity:B]\n[Ability:C]\nTriggerMode=Active\n"
            );
            let errors = compile_ini("invalid-host.ini", &input).unwrap_err();
            let matching: Vec<_> = errors
                .iter()
                .filter(|e| e.message.contains("HostKinds"))
                .collect();
            assert_eq!(matching.len(), 1, "{meta} {kinds:?}: {errors:?}");
            assert_eq!(matching[0].line, 2);
        }
    }
}

#[test]
fn native_duplicate_and_conflicting_defaults_are_rejected() {
    for key in [
        "Speed",
        "SpeedPerTick",
        "Thrust",
        "@Preset",
        "@PublicBinding",
    ] {
        assert!(compile_ini("x", &DRIVE.replace("OldSpeed", key)).is_err());
    }
    let duplicate = format!(
        "{DRIVE}[PresetCompat:Another]\nPreset=Drive\nHostKinds=Locomotor\nMap.Speed=OldSpeed\n"
    );
    assert!(compile_ini("dup", &duplicate).is_err());
    let calls = format!("{DRIVE}[Locomotor:L]\n@Preset=Drive(0.25),Drive(0.5)\n");
    assert!(
        compile_ini("x", &calls)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("conflicting defaults"))
    );
    assert!(compile_ini("x", &format!("{calls}SpeedPerTick=0.75\n")).is_ok());
    assert!(
        compile_ini(
            "legacy",
            &DRIVE.replace("Field=SpeedPerTick", "Field=SpeedPerTick\nMode=Legacy")
        )
        .is_err()
    );
}

#[test]
fn removed_fields_are_unavailable_even_via_preset_libraries() {
    use engine_schema::vrules::compile_preset_library;
    for (host, fields) in [
        (
            "Entity",
            &["Components", "WeaponSlot", "Collider.Enabled"][..],
        ),
        (
            "Locomotor",
            &[
                "Acceleration",
                "AngularTurns",
                "Deceleration",
                "MinSpeed",
                "Speed",
                "TurnRate",
                "Trajectory",
                "Height",
                "BallisticAim",
                "CarryOverResidual",
                "SubCellSlots",
            ][..],
        ),
    ] {
        for &key in fields {
            let library = format!(
                "[Preset:Alias]\nHostKinds={host}\nArguments=Value\nType.Value=Int\n[PresetCompat:Alias]\nHostKinds={host}\nPreset=Alias\nMap.Value={key}\n"
            );
            let check = |errors: &[engine_schema::Diagnostic]| {
                assert!(
                    errors.iter().any(|d| d.line == 8
                        && d.message.contains("reserved")
                        && d.message.contains(key)),
                    "{host}.{key}: {errors:?}"
                );
            };
            check(&compile_ini("blocked.ini", &library).unwrap_err());
            check(
                &compile_preset_library(&[IniLayer {
                    name: "blocked.ini",
                    text: &library,
                }])
                .unwrap_err(),
            );
            let raw = format!("[{host}:Native]\n{key}=1\n");
            assert!(
                compile_ini("blocked.ini", &raw)
                    .unwrap_err()
                    .iter()
                    .any(|d| d.line == 2 && d.message.contains(key)),
                "{host}.{key}"
            );
        }
    }
}

#[test]
fn unused_bindings_and_templates_cannot_publish_retired_native_keys() {
    for source in [
        DRIVE.replace("Field=SpeedPerTick","Field=Trajectory"),
        "[PresetSection:Manager]\nKind=QueueManager\nName=Queue\nService.Replace=300\n".to_string(),
        "[PresetSection:Manager]\nKind=QueueManager\nName=Queue\nMode=SingleThread\n".to_string(),
        "[PresetSection:Step]\nKind=CastStep\nName=Fire\nRange=5\n".to_string(),
        "[PresetSection:Shape]\nKind=Locomotor\nName=Motor\nMode=Ground\nSpeed=6\n".to_string(),
        "[Preset:Group]\nBindings=Assign\n[PresetBinding:Assign]\nSelect=Tag:Units\nField=Components\nValue=Whatever\n".to_string(),
    ] {
        let errors = compile_ini("unused.ini", &source).unwrap_err();
        assert!(errors.iter().any(|d|d.message.contains("retired")),"{errors:?}");
        assert!(engine_schema::vrules::compile_preset_library(&[IniLayer{name:"unused.ini",text:&source}]).is_err());
    }
}
