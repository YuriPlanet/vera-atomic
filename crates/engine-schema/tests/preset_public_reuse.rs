// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    IniLayer,
    vrules::{
        StripMode, compile_preset_library, compile_with_preset_packs, export_runtime_rules,
        read_runtime_rules,
    },
};

#[test]
fn reused_public_shared_sections_export_unless_author_revokes_them() {
    let library = "[Preset:Share]\nArguments=Name\nRequired=Name\nTemplates=SharedTagTemplate,SharedSlotTemplate,HiddenCounterTemplate\n\
[PresetSection:SharedTagTemplate]\nKind=Tag\nName=SharedTag\nEnsure=yes\nPublicName=yes\n\
[PresetSection:SharedSlotTemplate]\nKind=UiSlot\nName=SharedSlot\nEnsure=yes\nPublicName=yes\n\
[PresetSection:HiddenCounterTemplate]\nKind=Counter\nName=${Name}_Private\nScope=Entity\nMin=0\nMax=1\nInitial=0\n";
    let pack = compile_preset_library(&[IniLayer {
        name: "library.ini",
        text: library,
    }])
    .unwrap();
    let base =
        "[Tag:SharedTag]\n[UiSlot:SharedSlot]\n[Entity:Host]\n@Preset=Share(Name=SecretCounter)\n";
    let earlier = "[Tag:SharedTag]\n@PublicBinding=yes\n[UiSlot:SharedSlot]\n@PublicBinding=yes\n";
    for (earlier, overlay, exported) in [
        ("", "", true),
        (
            earlier,
            "[Tag:SharedTag]\n@PublicBinding=no\n[UiSlot:SharedSlot]\n@PublicBinding=no\n",
            false,
        ),
    ] {
        let compilation = compile_with_preset_packs(
            std::slice::from_ref(&pack),
            &[
                IniLayer {
                    name: "earlier.ini",
                    text: earlier,
                },
                IniLayer {
                    name: "base.ini",
                    text: base,
                },
                IniLayer {
                    name: "overlay.ini",
                    text: overlay,
                },
            ],
        )
        .unwrap();
        let bytes = export_runtime_rules(&compilation, StripMode::Bindings).unwrap();
        let decoded = read_runtime_rules(&bytes).unwrap();
        assert_eq!(decoded.symbols.tag("SharedTag").is_some(), exported);
        assert_eq!(
            decoded.symbols.iter().any(|s| s.name == "SharedSlot"),
            exported
        );
        assert!(
            decoded
                .symbols
                .iter()
                .all(|s| !s.name.contains("SecretCounter") && !s.private_to_preset_pack)
        );
        assert!(
            !bytes
                .windows("SecretCounter".len())
                .any(|w| w == b"SecretCounter")
        );
    }
}

#[test]
fn reused_private_template_does_not_publish_an_existing_section() {
    let library = "[Preset:Private]\nArguments=Name\nRequired=Name\nTemplates=Hidden\n\
[PresetSection:Hidden]\nKind=Tag\nName=${Name}\nEnsure=yes\n";
    let pack = compile_preset_library(&[IniLayer {
        name: "library.ini",
        text: library,
    }])
    .unwrap();
    for (flag, exported) in [("", false), ("@PublicBinding=yes\n", true)] {
        let rules =
            format!("[Tag:AuthorTag]\n{flag}[Entity:Host]\n@Preset=Private(Name=AuthorTag)\n");
        let compilation = compile_with_preset_packs(
            std::slice::from_ref(&pack),
            &[IniLayer {
                name: "rules.ini",
                text: &rules,
            }],
        )
        .unwrap();
        let bytes = export_runtime_rules(&compilation, StripMode::Bindings).unwrap();
        assert_eq!(
            read_runtime_rules(&bytes)
                .unwrap()
                .symbols
                .tag("AuthorTag")
                .is_some(),
            exported
        );
    }
}
