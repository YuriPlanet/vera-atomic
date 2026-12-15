// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{ActorSelector, CellSelector, EffectOp, FogMode, Relation, compile_ini};

#[test]
fn defaults_and_native_fog_are_typed_and_order_independent() {
    let default = compile_ini("empty.ini", "[Entity:Scout]\n").unwrap();
    let fog = default.rules.fog_of_war();
    assert!(!fog.enabled);
    assert_eq!(fog.mode, FogMode::ShroudAndFog);
    assert!(fog.share_alliance_vision);
    assert_eq!(fog.radar_condition, None);
    assert_eq!(default.rules.entities[0].vision_radius, 0);
    let text = "[FogOfWar]\nEnabled=yes\nMode=FogOnly\nShareAllianceVision=no\nRadarCondition=Available\n[Condition:Available]\nOp=Cond_Always\n[Entity:Scout]\nVision.Radius=64\n[Effect:ScoutReveal]\nOp=Eff_RevealArea(TargetCell,64,0)\n[Effect:Jam]\nOp=Eff_ShroudArea(Self,4,Enemy)\n";
    let compiled = compile_ini("fog.ini", text).unwrap();
    assert!(compiled.rules.fog_of_war().enabled);
    assert_eq!(compiled.rules.fog_of_war().mode, FogMode::FogOnly);
    assert!(!compiled.rules.fog_of_war().share_alliance_vision);
    assert!(compiled.rules.fog_of_war().radar_condition.is_some());
    assert_eq!(compiled.rules.entities[0].vision_radius, 64);
    assert!(compiled.rules.effects.iter().any(|e| e.op
        == Some(EffectOp::RevealArea {
            beneficiary: None,
            if_hidden: false,
            center: CellSelector::TargetCell,
            radius: 64,
            duration_frames: 0
        })));
    assert!(compiled.rules.effects.iter().any(|e| e.op
        == Some(EffectOp::ShroudArea {
            center: CellSelector::Actor(ActorSelector::Self_),
            radius: 4,
            relation: Relation::Enemy
        })));
    let reordered = "[Effect:Jam]\nOp=Eff_ShroudArea(Self,4,Enemy)\n[Entity:Scout]\nVision.Radius=64\n[Effect:ScoutReveal]\nOp=Eff_RevealArea(TargetCell,64,0)\n[Condition:Available]\nOp=Cond_Always\n[FogOfWar]\nRadarCondition=Available\nShareAllianceVision=no\nMode=FogOnly\nEnabled=yes\n";
    assert_eq!(
        compiled.rules.to_bytes(),
        compile_ini("again.ini", reordered)
            .unwrap()
            .rules
            .to_bytes()
    );
    assert_ne!(compiled.rules.to_bytes(), default.rules.to_bytes());
}

#[test]
fn strict_singleton_references_and_bounded_effects_reject_invalid_input() {
    for text in [
        "[FogOfWar:Extra]\nEnabled=yes\n",
        "[FogOfWar]\nEnabled=yes\n[FogOfWar]\nEnabled=no\n",
        "[FogOfWar]\nMode=Unknown\n",
        "[FogOfWar]\nUnknown=yes\n",
        "[FogOfWar]\nRadarCondition=Missing\n",
        "[Entity:X]\nVision.Radius=65\n",
        "[Entity:X]\nVision.Radius=-1\n",
        "[Effect:E]\nOp=Eff_RevealArea(TargetCell,65,1)\n",
        "[Effect:E]\nOp=Eff_RevealArea(TargetCell,1,-1)\n",
        "[Effect:E]\nOp=Eff_RevealArea(Bad,1,1)\n",
        "[Effect:E]\nOp=Eff_ShroudArea(Self,1,Everyone)\n",
        "[Effect:E]\nOp=Eff_ShroudArea(Self,65,Enemy)\n",
    ] {
        assert!(compile_ini("bad.ini", text).is_err(), "accepted {text}");
    }
    for mode in ["ShroudAndFog", "ShroudOnly", "FogOnly"] {
        assert!(compile_ini("valid.ini", &format!("[FogOfWar]\nMode={mode}\n")).is_ok());
    }
    for relation in ["Self", "Ally", "Enemy", "Neutral"] {
        let text = format!(
            "[Effect:A]\nOp=Eff_RevealArea(Target,0,4294967295)\n[Effect:B]\nOp=Eff_ShroudArea(TargetCell,0,{relation})\n"
        );
        assert!(compile_ini("valid.ini", &text).is_ok(), "{relation}");
    }
    assert!(
        compile_ini(
            "bad.ini",
            "[Effect:E]\nOp=Eff_RevealArea(Self,1,4294967296)\n"
        )
        .is_err()
    );
}

#[test]
fn vision_radius_works_with_preset_and_compat_expansion() {
    let input = "[Preset:Sight]\nArguments=Radius\nPositional=Radius\nRequired=Radius\nType.Radius=Int\nBindings=SightBinding\n[PresetBinding:SightBinding]\nSelect=Self\nField=Vision.Radius\nValue=${Radius}\n[PresetCompat:OldSight]\nPreset=Sight\nMap.Radius=OldRadius\n[Entity:Preset]\n@Preset=Sight(7)\n[Entity:Compat]\nOldRadius=12\n[Entity:Explicit]\n@Preset=Sight(7)\nVision.Radius=9\n";
    let c = compile_ini("preset.ini", input).unwrap();
    for (name, value) in [("Preset", 7), ("Compat", 12), ("Explicit", 9)] {
        let id = c.symbols.template(name).unwrap();
        assert_eq!(c.rules.entities[id.0 as usize].vision_radius, value);
    }
}
