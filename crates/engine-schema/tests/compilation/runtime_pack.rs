// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    IniLayer, RuleKind, compile_ini,
    vrules::{
        StripMode, compile_preset_library, compile_with_preset_packs, export_runtime_rules,
        export_runtime_rules_with_bindings, read_runtime_rules,
    },
};
use sha2::{Digest, Sha256};

const FIXTURES: [(&str, &str); 6] = [
    (
        "weapons.ini",
        include_str!("../fixtures/rule_compiler/01_weapons.ini"),
    ),
    (
        "harvesting.ini",
        include_str!("../fixtures/rule_compiler/02_harvesting.ini"),
    ),
    (
        "shield.ini",
        include_str!("../fixtures/rule_compiler/03_shield.ini"),
    ),
    (
        "chronosphere.ini",
        include_str!("../fixtures/rule_compiler/04_chronosphere.ini"),
    ),
    (
        "factory.ini",
        include_str!("../fixtures/rule_compiler/05_factory.ini"),
    ),
    (
        "reward.ini",
        include_str!("../fixtures/rule_compiler/06_production_reward.ini"),
    ),
];

fn assert_round_trip(name: &str, text: &str) {
    let original = compile_ini(name, text).unwrap_or_else(|e| panic!("{name}: {e:#?}"));
    for strip in [StripMode::Bindings, StripMode::All] {
        let bytes = export_runtime_rules(&original, strip).unwrap();
        let loaded = read_runtime_rules(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(original.rules, loaded.rules, "{name}: typed tables");
        assert_eq!(
            original.rules.to_bytes(),
            loaded.rules.to_bytes(),
            "{name}: bytes"
        );
        assert_eq!(
            original.rules.fingerprint(),
            loaded.rules.fingerprint(),
            "{name}: fingerprint"
        );
        assert_eq!(
            original.rules.simulation_fingerprint(),
            loaded.rules.simulation_fingerprint(),
            "{name}: simulation fingerprint"
        );
        if strip == StripMode::All {
            assert_eq!(
                loaded.symbols.iter().count(),
                0,
                "{name}: stripped bindings"
            );
        }
    }
}

#[test]
fn authored_fixtures_round_trip_all_typed_tables() {
    for (name, text) in FIXTURES {
        assert_round_trip(name, text);
    }
}

#[test]
fn nondefault_fog_and_navigation_round_trip() {
    let text = "[Tag:M]\n[Tag:O]\n[Condition:Available]\nOp=Cond_Always\n\
[Entity:Scout]\nVision.Radius=64\nThreat.Strength=7\nThreat.Range=2\nThreatAvoidanceCoefficient=4\n\
[FogOfWar]\nEnabled=yes\nMode=FogOnly\nShareAllianceVision=no\nRadarCondition=Available\n\
[Pathfinding]\nPassageRules=Rule(M,O,Self,Visible,Prospective(7)),Rule(Any,Any,Enemy,Hidden,Block)\nFollowingTrailMultiplier=3\nOutsidePlayableTag=M\nCorridorRetry=yes\n\
[SurfaceSpan:Bridge]\nSurfaceId=7\nFrom=1,2\nTo=3,4\nHeight=6\nLandType=Road\n\
[SurfaceLink:Entry]\nFrom=0,2,0\nTo=1,2,7\nEntryDirections=E,SE\n";
    let rules = compile_ini("navigation.ini", text).unwrap().rules;
    assert!(rules.to_bytes().windows(11).any(|w| w == b"NAVIGATION\0"));
    assert_round_trip("navigation.ini", text);
}

#[test]
fn beach_surfaces_and_material_speeds_round_trip() {
    let text = "[Locomotor:Hover]\nMode=Ground\nSurfaces=Ground|Water|Beach\n\
                SpeedByLand=Beach(0.75),Water(1)\nUphillSpeedFactor=0.5\n\
                [Locomotor:Jump]\nMode=Teleport\nSurfaces=Beach\n\
                [Entity:Yard]\nBlueprint=yes\nFootprint=Offset(0,0)\n\
                Footprint.Surfaces=Beach\nFootprint.Adjacent=Ground|Beach\nExitSurfaces=Water|Beach\n";
    assert_round_trip("shore.ini", text);
}

#[test]
fn bindings_retain_public_names_but_strip_internal_sources() {
    let library = "[Preset:Mark]\nTemplates=HiddenMarkTemplate\n\
[PresetSection:HiddenMarkTemplate]\nKind=Tag\nName=SharedMark\nEnsure=yes\nPublicName=yes\n";
    let text = "[Entity:Unit]\n@PublicBinding=yes\n@Preset=Mark()\n\
[Condition:ExternalCondition]\n@PublicBinding=yes\nOp=Cond_Always\n\
[Event:SecretEvent]\nEvent=OnReachTarget\nCondition=ExternalCondition\n\
[Effect:SecretEffect]\nOp=Eff_DestroyEntity(Self)\n";
    let pack = compile_preset_library(&[IniLayer {
        name: "hidden-library.ini",
        text: library,
    }])
    .unwrap();
    let compiled = compile_with_preset_packs(
        &[pack],
        &[IniLayer {
            name: "hidden-source.ini",
            text,
        }],
    )
    .unwrap();
    let bytes = export_runtime_rules(&compiled, StripMode::Bindings).unwrap();
    let loaded = read_runtime_rules(&bytes).unwrap();
    assert!(loaded.symbols.template("Unit").is_some());
    assert!(loaded.symbols.tag("SharedMark").is_some());
    assert!(loaded.symbols.iter().any(|s| s.name == "ExternalCondition"));
    for hidden in [
        "hidden-source.ini",
        "HiddenMarkTemplate",
        "SecretEvent",
        "SecretEffect",
    ] {
        assert!(
            !bytes.windows(hidden.len()).any(|w| w == hidden.as_bytes()),
            "leaked {hidden}"
        );
    }
    let stripped = export_runtime_rules(&compiled, StripMode::All).unwrap();
    assert!(
        read_runtime_rules(&stripped)
            .unwrap()
            .symbols
            .iter()
            .next()
            .is_none()
    );
    for name in ["SharedMark", "Unit", "ExternalCondition"] {
        assert!(
            !stripped.windows(name.len()).any(|w| w == name.as_bytes()),
            "leaked {name}"
        );
    }
}

#[test]
fn only_explicit_public_bindings_survive_and_source_symbols_stay_available() {
    let text = "[Tag:PublicTag]\n@PublicBinding=yes\n[Tag:PrivateTag]\n\
[Counter:PublicCounter]\n@PublicBinding=yes\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Counter:PrivateCounter]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Status:PublicStatus]\n@PublicBinding=yes\n[Status:PrivateStatus]\n\
[DataLink:PublicRelation]\n@PublicBinding=yes\nOnSourceLost=Detach\n\
[DataLink:PrivateRelation]\nOnSourceLost=Detach\n\
[Condition:PublicCondition]\n@PublicBinding=yes\nOp=Cond_Always\n\
[Condition:PrivateCondition]\nOp=Cond_Always\n\
[Entity:PublicUnit]\n@PublicBinding=yes\n[Entity:PrivateUnit]\n";
    let source = compile_ini("visibility.ini", text).unwrap();
    let bytes = export_runtime_rules(&source, StripMode::Bindings).unwrap();
    let loaded = read_runtime_rules(&bytes).unwrap();
    for name in [
        "PublicTag",
        "PublicCounter",
        "PublicStatus",
        "PublicRelation",
        "PublicCondition",
        "PublicUnit",
    ] {
        assert!(
            loaded.symbols.iter().any(|s| s.name == name),
            "missing {name}"
        );
    }
    assert!(
        loaded.symbols.tag("PublicUnit").is_some(),
        "public entity name tag"
    );
    for name in [
        "PrivateTag",
        "PrivateCounter",
        "PrivateStatus",
        "PrivateRelation",
        "PrivateCondition",
        "PrivateUnit",
    ] {
        assert!(
            source.symbols.iter().any(|s| s.name == name),
            "INI diagnostics lost {name}"
        );
        assert!(
            !loaded.symbols.iter().any(|s| s.name == name),
            "exposed {name}"
        );
        assert!(
            !bytes.windows(name.len()).any(|w| w == name.as_bytes()),
            "leaked {name}"
        );
    }
    let stripped = export_runtime_rules(&source, StripMode::All).unwrap();
    assert_eq!(
        read_runtime_rules(&stripped)
            .unwrap()
            .symbols
            .iter()
            .count(),
        0
    );
}

#[test]
fn explicit_external_selection_is_checked_and_respects_strip_all() {
    let source = compile_ini(
        "selected.ini",
        "[Entity:Visible]\n[Condition:Enabled]\nOp=Cond_Always\n",
    )
    .unwrap();
    let names = [
        (RuleKind::Entity, "Visible"),
        (RuleKind::Condition, "Enabled"),
    ];
    let loaded = read_runtime_rules(
        &export_runtime_rules_with_bindings(&source, StripMode::Bindings, &names).unwrap(),
    )
    .unwrap();
    assert!(loaded.symbols.template("Visible").is_some());
    assert!(loaded.symbols.iter().any(|s| s.name == "Enabled"));
    assert_eq!(
        read_runtime_rules(
            &export_runtime_rules_with_bindings(&source, StripMode::All, &names).unwrap()
        )
        .unwrap()
        .symbols
        .iter()
        .count(),
        0
    );
    assert!(
        export_runtime_rules_with_bindings(
            &source,
            StripMode::Bindings,
            &[(RuleKind::Entity, "Missing")]
        )
        .is_err()
    );
    assert!(
        export_runtime_rules_with_bindings(
            &source,
            StripMode::Bindings,
            &[(RuleKind::Event, "Visible")]
        )
        .is_err()
    );
}

#[test]
fn explicit_selection_cannot_publish_a_private_preset_symbol() {
    let library = "[Preset:Meter]\nTemplates=PrivateCounter\nBindings=Mount\n\
[PresetSection:PrivateCounter]\nKind=Counter\nName=${Entity}_Secret\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[PresetBinding:Mount]\nSelect=Self\nField=Counters\nValue=${Entity}_Secret\n";
    let pack = compile_preset_library(&[IniLayer {
        name: "library.ini",
        text: library,
    }])
    .unwrap();
    let source = compile_with_preset_packs(&[pack], &[IniLayer { name: "mod.ini", text: "[Entity:Unit]\n@Preset=Meter()\n[Counter:Ordinary]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n" }]).unwrap();
    let private = source
        .symbols
        .iter()
        .find(|s| s.kind == RuleKind::Counter && s.private_to_preset_pack)
        .expect("private preset counter");
    assert!(matches!(
        export_runtime_rules_with_bindings(
            &source,
            StripMode::Bindings,
            &[(private.kind, &private.name)]
        ),
        Err(engine_schema::vrules::PackError::InvalidReference(_))
    ));
    assert!(
        export_runtime_rules_with_bindings(
            &source,
            StripMode::Bindings,
            &[(RuleKind::Counter, "Ordinary")]
        )
        .is_ok()
    );
}

fn reseal(bytes: &mut [u8]) {
    let n = u32::from_le_bytes(bytes[58..62].try_into().unwrap()) as usize;
    let fingerprint = bytes[62..62 + n]
        .iter()
        .fold(0xcbf29ce484222325_u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
        });
    bytes[10..18].copy_from_slice(&fingerprint.to_le_bytes());
    let mut hash = Sha256::new();
    hash.update(&bytes[..26]);
    hash.update(&bytes[58..]);
    bytes[26..58].copy_from_slice(&hash.finalize());
}

#[test]
fn resealed_invalid_rules_magic_is_rejected() {
    let compiled = compile_ini("ground", "[Locomotor:G]\nMode=Ground\n").unwrap();
    let mut bytes = export_runtime_rules(&compiled, StripMode::All).unwrap();
    assert_eq!(&bytes[62..65], &[0x56, 0x41, 0]);
    bytes[64] = 255;
    reseal(&mut bytes);
    assert!(read_runtime_rules(&bytes).is_err());
}

#[test]
fn valid_checksum_and_fingerprint_do_not_hide_invalid_typed_ids() {
    let base = "[Entity:E]\nAbilities=A\n[Ability:A]\nTriggerMode=Active\n[Ability:B]\nTriggerMode=Active\n";
    let original = compile_ini("one.ini", base).unwrap();
    let other = compile_ini("two.ini", &base.replace("Abilities=A", "Abilities=B")).unwrap();
    let a = original.rules.to_bytes();
    let b = other.rules.to_bytes();
    let differences: Vec<_> = a
        .iter()
        .zip(&b)
        .enumerate()
        .filter(|(_, (x, y))| x != y)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        differences.len(),
        1,
        "mount change must isolate a single ID byte"
    );
    let mut bytes = export_runtime_rules(&original, StripMode::All).unwrap();
    bytes[62 + differences[0]] = 255;
    reseal(&mut bytes);
    assert!(
        read_runtime_rules(&bytes).is_err(),
        "invalid typed ID accepted"
    );
}

#[test]
fn valid_checksum_and_fingerprint_do_not_hide_a_condition_cycle() {
    let base =
        "[Condition:A]\nNot=B\n[Condition:B]\nOp=Cond_Always\n[Condition:C]\nOp=Cond_Always\n";
    let original = compile_ini("acyclic.ini", base).unwrap();
    let other = compile_ini("acyclic2.ini", &base.replace("Not=B", "Not=C")).unwrap();
    let a = original.rules.to_bytes();
    let b = other.rules.to_bytes();
    let differences: Vec<_> = a
        .iter()
        .zip(&b)
        .enumerate()
        .filter(|(_, (x, y))| x != y)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        differences.len(),
        1,
        "condition change must isolate one reference byte"
    );
    let mut bytes = export_runtime_rules(&original, StripMode::All).unwrap();
    bytes[62 + differences[0]] = 0; // A references itself.
    reseal(&mut bytes);
    assert!(
        read_runtime_rules(&bytes).is_err(),
        "cyclic condition accepted"
    );
}

#[test]
fn valid_checksum_does_not_hide_an_invalid_external_binding() {
    for text in [
        "[Entity:E]\n@PublicBinding=yes\n",
        "[DataLink:Flow]\n@PublicBinding=yes\nOnSourceLost=Detach\n",
    ] {
        let compiled = compile_ini("binding.ini", text).unwrap();
        let mut bytes = export_runtime_rules(&compiled, StripMode::Bindings).unwrap();
        let rules_len = u32::from_le_bytes(bytes[58..62].try_into().unwrap()) as usize;
        let bindings = 62 + rules_len;
        assert!(u32::from_le_bytes(bytes[bindings..bindings + 4].try_into().unwrap()) > 0);
        bytes[bindings + 5..bindings + 9].copy_from_slice(&u32::MAX.to_le_bytes());
        reseal(&mut bytes);
        assert!(matches!(
            read_runtime_rules(&bytes),
            Err(engine_schema::vrules::PackError::InvalidReference(_))
        ));
    }
}

#[test]
fn resealed_payload_cannot_bypass_event_or_nested_ability_operation_validation() {
    let examples = [
        (
            "[Event:E]\nEvent=OnPeriodicTick(1)\n",
            "OnPeriodicTick(1)",
            "OnPeriodicTick(2)",
            false,
        ),
        (
            "[Ability:A]\nTriggerMode=Active\nEffects=Eff_SetModifier(Self,Self,Range,1)\n",
            "Range,1)",
            "Range,2)",
            true,
        ),
    ];
    for (text, from, to, fixed_point) in examples {
        let source = compile_ini("valid.ini", text).unwrap();
        let alternative = compile_ini("other.ini", &text.replace(from, to)).unwrap();
        let original_bytes = source.rules.to_bytes();
        let other_bytes = alternative.rules.to_bytes();
        let differences: Vec<_> = original_bytes
            .iter()
            .zip(&other_bytes)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(
            differences.len(),
            1,
            "test input must isolate the operation value"
        );
        let mut pack = export_runtime_rules(&source, StripMode::All).unwrap();
        let index = 62 + differences[0];
        if fixed_point {
            pack[index + 3] = 0x80;
        } else {
            pack[index] = 0;
        }
        reseal(&mut pack);
        assert!(
            read_runtime_rules(&pack).is_err(),
            "invalid operation accepted: {from}"
        );
    }
}

#[test]
fn previous_selection_capture_preserves_its_source_in_both_stripping_modes() {
    assert_round_trip(
        "previous.ini",
        "[SearchArea:Area]
Radius=1
SurfaceSource=Contact
[Ability:Shift]
TriggerMode=Active
CastSteps=Pick,Commit
[CastStep:Pick]
Input=Cell
[CastStep:Commit]
Input=Cell
CaptureArea=Area
CaptureOrigin=Previous
Effects=Eff_Relocate(TargetGroup,TargetCell)
",
    );
}

#[test]
fn link_forwarding_preserves_the_exact_order_permissions() {
    assert_round_trip(
        "forward.ini",
        "[DataLink:AllKinds]\nOnSourceLost=Detach\nForward=Move,AttackMove,Patrol,Stop,Guard,Attack,ForceAttack,Dispatch\n[DataLink:Subset]\nOnSourceLost=Keep\nForward=ForceAttack,Dispatch\n",
    );
}
