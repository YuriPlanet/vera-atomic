// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn skirmish_pack_audio_visual_and_hotkey_parity() {
    use crate::presentation::audio::AudioEvent;
    use crate::visuals::Remap;
    use engine_render_proto::{
        Handle, Layer as RenderLayer,
        fx::{Cue, CueKind, Point, Pose},
    };

    let (compiled, path) = compile_skirmish_pack();
    let symbols = &compiled.symbols;
    let audio = AudioConfig::compile(
        "audio.ini",
        &crate::ini::read_bundle(&path.join("audio.ini"), 1024 * 1024).unwrap(),
        symbols,
    )
    .unwrap();
    let point = Point { x: 0, y: 0, z: 0 };
    let ready_building = audio
        .trigger_ui(
            AudioEvent::Ready,
            Some(symbols.template("GAPOWR").unwrap().0),
            1,
            0,
            point,
        )
        .unwrap();
    let ready_unit = audio
        .trigger_ui(
            AudioEvent::Ready,
            Some(symbols.template("MTNK").unwrap().0),
            1,
            1,
            point,
        )
        .unwrap();
    assert_ne!(ready_building.sound, ready_unit.sound);
    assert!(
        audio
            .trigger_ui(AudioEvent::BaseUnderAttack, None, 1, 2, point)
            .is_some()
    );
    for mobile in ["CMIN", "HARV"] {
        let t = symbols.template(mobile).unwrap().0;
        assert!(
            audio
                .trigger_ui(AudioEvent::Move, Some(t), 1, 3, point)
                .is_some()
                && audio
                    .trigger_ui(AudioEvent::MoveStart, Some(t), 1, 3, point)
                    .is_none(),
            "movement voice without a borrowed engine start for {mobile}"
        );
    }
    for template in [
        "ATESLA",
        "TESLA",
        "GAWALL_OnMap",
        "NAWALL_OnMap",
        "CAOILD",
        "GAPOWR",
    ] {
        let cue = Cue {
            frame: 5,
            sequence: 0,
            kind: CueKind::EntityDestroyed {
                contact_source: None,
                ability: None,
                entity: Handle(1),
                template: symbols.template(template).unwrap().0,
                pose: Some(Pose {
                    position: point,
                    layer: RenderLayer::Ground,
                    surface_id: 0,
                }),
                warhead: None,
            },
        };
        // Only dedicated DieSound samples use the cue. The chosen SHP supplies its own report.
        assert_eq!(
            audio.triggers(&[cue]).len(),
            usize::from(template == "GAPOWR"),
            "destroyed {template}"
        );
    }
    for (template, asset) in [("E1", "igensqua"), ("HTNK", "vcrusha")] {
        let cue = Cue {
            frame: 5,
            sequence: 0,
            kind: CueKind::EntityDestroyed {
                contact_source: Some(Handle(2)),
                ability: None,
                entity: Handle(1),
                template: symbols.template(template).unwrap().0,
                pose: Some(Pose {
                    position: point,
                    layer: RenderLayer::Ground,
                    surface_id: 0,
                }),
                warhead: None,
            },
        };
        let triggers = audio.triggers(&[cue]);
        assert_eq!(triggers.len(), 1);
        assert_eq!(audio.sound(triggers[0].sound).unwrap().asset, asset);
    }
    for (event, assets) in [
        (
            AudioEvent::TagEntered(symbols.tag("Superweapon_NAMISLReady").unwrap().0),
            ["ceva003", "csof003", "cyur003"],
        ),
        (
            AudioEvent::Broadcast(symbols.ability("NukeSpecial").unwrap().0),
            ["ceva002", "csof002", "cyur002"],
        ),
    ] {
        for (side, asset) in [(1, assets[0]), (5, assets[1]), (9, assets[2])] {
            let trigger = audio
                .trigger_for_side(event, None, Some(side), 1, 0, point)
                .unwrap_or_else(|| panic!("{event:?} side {side}"));
            assert_eq!(audio.sound(trigger.sound).unwrap().asset, asset);
        }
    }
    let siren = symbols.template("Superweapon_NukeTargetSiren").unwrap().0;
    let cue = Cue {
        frame: 1,
        sequence: 0,
        kind: CueKind::Emitted {
            entity: Handle(1),
            template: siren,
            pose: Pose {
                position: point,
                layer: RenderLayer::Ground,
                surface_id: 0,
            },
        },
    };
    let triggers = audio.triggers(&[cue]);
    assert_eq!(triggers.len(), 1);
    let sound = audio.sound(triggers[0].sound).unwrap();
    assert_eq!(sound.asset, "snuksire");
    assert_eq!(
        sound.spatial.mode,
        crate::presentation::audio::SourceMode::Global
    );
    for (template, asset) in [
        ("Superweapon_NukeBall", "snukintr"),
        ("Superweapon_NuclearMushroom", "snukexpl"),
    ] {
        let template = symbols.template(template).unwrap().0;
        let cue = Cue {
            frame: 1,
            sequence: 0,
            kind: CueKind::Emitted {
                entity: Handle(1),
                template,
                pose: Pose {
                    position: point,
                    layer: RenderLayer::Ground,
                    surface_id: 0,
                },
            },
        };
        let triggers = audio.triggers(&[cue]);
        assert_eq!(triggers.len(), 1);
        let sound = audio.sound(triggers[0].sound).unwrap();
        assert_eq!(sound.asset, asset);
    }

    #[cfg(feature = "window")]
    for (clip, asset) in [
        ("Anim_twlt070", "gexpifva"),
        ("Anim_s_bang48", "gexp11a"),
        ("Anim_s_brnl58", "gexp14a"),
        ("Anim_RetailDeathExplosion", "gexp14a"),
        ("Anim_s_tumu60", "gexp15a"),
        ("Anim_InfBlast", "gexpshaa"),
        ("Anim_InfShock", "igenzapa"),
        ("TWLT026", "gexpshaa"),
        ("TWLT036", "gexp06a"),
    ] {
        let event = audio.trigger_animation(clip, true, 0, 0, point).unwrap();
        assert_eq!(audio.sound(event.sound).unwrap().asset, asset);
    }

    let visuals = VisualConfig::compile_for_theater(
        "visuals.ini",
        &crate::visuals::VisualConfig::read(path.join("visuals.ini")).unwrap(),
        &compiled.rules,
        symbols,
        Some("TEMPERATE"),
    )
    .unwrap();
    for defense in ["ATESLA", "TESLA"] {
        let id = symbols.template(defense).unwrap().0;
        assert_eq!(visuals.definition(id).unwrap().remap, Remap::House);
        let layers = visuals.layers(id);
        assert!(layers.iter().any(|l| l.name == "Layer_DamagedBody"));
        assert!(
            layers
                .iter()
                .any(|l| l.name == "Layer_Active" && l.pickable)
        );
        assert!(
            layers
                .iter()
                .any(|l| l.name == "Layer_ActiveDamaged" && l.pickable)
        );
        assert_eq!(
            visuals.periodic_emitters(id).len(),
            2,
            "smoke alternatives {defense}"
        );
        assert_eq!(
            visuals
                .emitters(id)
                .iter()
                .filter_map(|style| style.beam())
                .collect::<Vec<_>>(),
            if defense == "TESLA" {
                vec!["beam_tesladefense"]
            } else {
                vec![]
            }
        );
    }
    let nacnst = symbols.template("NACNST").unwrap().0;
    assert!(
        !visuals
            .layers(nacnst)
            .iter()
            .any(|l| l.name == "Layer_Activity")
    );
    for beacon in ["Layer_Beacon", "Layer_BeaconDamaged"] {
        assert!(
            visuals
                .layers(nacnst)
                .iter()
                .any(|l| l.name == beacon && l.pickable)
        );
    }
    let he_warhead = named_id(symbols, RuleKind::Warhead, "HE");
    for inf in ["E1", "E2", "ENGINEER"] {
        let def = visuals
            .definition(symbols.template(inf).unwrap().0)
            .unwrap();
        assert!(def.death_duration_for(Some(he_warhead)).is_some(), "{inf}");
    }
    assert!(
        visuals
            .layers(nacnst)
            .iter()
            .any(|l| l.name == "Layer_RepairIcon")
    );
    assert_eq!(
        visuals.emitters(symbols.template("MTNK").unwrap().0).len(),
        1
    );
}
