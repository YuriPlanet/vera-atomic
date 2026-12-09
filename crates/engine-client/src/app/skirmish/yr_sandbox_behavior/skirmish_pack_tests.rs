// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::sidebar::{TacticalAbility, TacticalTab};
use engine_schema::{RuleSources, compile_layers};

#[test]
fn skirmish_pack_sidebar_uses_resolved_rules_and_explicit_tactical_bindings() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&path.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let mut sidebar = Sidebar::new(
        SidebarConfig::compile(
            "sidebar.ini",
            &fs::read_to_string(path.join("sidebar.ini")).unwrap(),
            &compiled.rules,
            &compiled.symbols,
        )
        .unwrap(),
    );
    for tab in [
        TacticalTab::Structure,
        TacticalTab::Defense,
        TacticalTab::Infantry,
        TacticalTab::Unit,
    ] {
        assert!(sidebar.select_tactical_tab(tab));
    }
    let deploy = sidebar.tactical_bindings(TacticalAbility::Deploy);
    for name in [
        "Deploy",
        "DeploySoviet",
        "RepackAllied",
        "RepackSoviet",
        "GIDeploy",
        "GIUndeploy",
    ] {
        let ability = compiled.symbols.ability(name).unwrap();
        assert!(
            deploy.iter().any(|&(_, found)| found == ability),
            "missing {name}"
        );
    }
    for (name, panel) in [
        ("BuildGAPOWR", "Construction"),
        ("BuildNAPOWR", "Construction"),
        ("TrainGI", "Infantry"),
        ("TrainE2", "Infantry"),
        ("TrainGTNK", "Vehicles"),
        ("TrainHTNK", "Vehicles"),
    ] {
        let button = UiButtonId(named_id(&compiled.symbols, RuleKind::UiButton, name));
        assert_eq!(
            sidebar.canvas_button_ability(sidebar.panel_id(panel).unwrap(), button),
            compiled.symbols.ability(name)
        );
    }
}

fn named_id(symbols: &engine_schema::Symbols, kind: RuleKind, name: &str) -> u32 {
    symbols
        .iter()
        .find(|item| item.kind == kind && item.name == name)
        .unwrap()
        .id
}

#[test]
fn skirmish_pack_runtime_rules_retain_presentation_bindings() {
    use engine_schema::vrules::{StripMode, export_runtime_rules, read_runtime_rules};

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&path.join("rules.ini")).unwrap();
    let plain = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let runtime =
        read_runtime_rules(&export_runtime_rules(&plain, StripMode::Bindings).unwrap()).unwrap();
    assert_eq!(plain.rules.fingerprint(), runtime.rules.fingerprint());
    let sidebar = fs::read_to_string(path.join("sidebar.ini")).unwrap();
    let audio = fs::read_to_string(path.join("audio.ini")).unwrap();
    let visuals = fs::read_to_string(path.join("visuals.ini")).unwrap();
    SidebarConfig::compile("sidebar.ini", &sidebar, &runtime.rules, &runtime.symbols).unwrap();
    AudioConfig::compile("audio.ini", &audio, &runtime.symbols).unwrap();
    for theater in ["TEMPERATE", "SNOW", "URBAN", "NEWURBAN", "DESERT", "LUNAR"] {
        VisualConfig::compile_for_theater(
            "visuals.ini",
            &visuals,
            &runtime.rules,
            &runtime.symbols,
            Some(theater),
        )
        .unwrap();
    }
}

#[test]
fn skirmish_pack_audio_binds_mobile_unit_commands_and_weapons() {
    use crate::presentation::audio::AudioEvent;
    use engine_render_proto::fx::{Cue, CueKind, Point, Pose};
    use engine_render_proto::{Handle, Layer as RenderLayer};

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&path.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let audio = AudioConfig::compile(
        "audio.ini",
        &fs::read_to_string(path.join("audio.ini")).unwrap(),
        &compiled.symbols,
    )
    .unwrap();
    let point = Point { x: 0, y: 0, z: 0 };
    for name in [
        "AMCV",
        "SMCV",
        "CMIN",
        "HARV",
        "GI",
        "GI_Deployed",
        "E2",
        "ENGINEER",
        "GTNK",
        "HTNK",
        "FV",
        "HTK",
    ] {
        let template = compiled.symbols.template(name).unwrap().0;
        for event in [AudioEvent::Select, AudioEvent::Move, AudioEvent::Attack] {
            assert!(
                audio
                    .trigger_ui(event, Some(template), 1, 0, point)
                    .is_some(),
                "{name} {event:?}"
            );
        }
    }
    let pose = Pose {
        position: point,
        layer: RenderLayer::Ground,
        surface_id: 0,
    };
    for (name, ability) in [
        ("GI", "GIPrimary"),
        ("GI_Deployed", "GIDeployedPrimary"),
        ("E2", "E2Primary"),
        ("GTNK", "GTNKPrimary"),
        ("HTNK", "HTNKPrimary"),
        ("FV", "FVPrimary"),
        ("HTK", "HTKPrimary"),
        ("HARV", "HARVPrimary"),
        ("GAPILL", "PillboxPrimary"),
        ("NALASR", "SentryPrimary"),
    ] {
        let cue = Cue {
            frame: 1,
            sequence: 0,
            kind: CueKind::WeaponFired {
                source: Handle(1),
                source_template: compiled.symbols.template(name).unwrap().0,
                ability: compiled.symbols.ability(ability).unwrap().0,
                source_pose: pose,
                facing: 0,
                target: None,
                aim: pose,
            },
        };
        assert_eq!(audio.triggers(&[cue]).len(), 1, "{name} {ability}");
    }
}
