// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::sprite::{SpriteFrame, SpriteInstance};
use std::sync::Arc;

fn sprite(handle: Handle) -> SpriteInstance {
    SpriteInstance {
        entity: handle,
        frame: Arc::new(SpriteFrame::new(1, 1, 0, 0, vec![255; 4], vec![0.0])),
        position: [0.0; 3],
        opacity: 0.75,
        tint: [1.0; 3],
        lighting: [0.8, 0.7, 0.6, 0.5],
        primary: true,
        pickable: true,
        pick_through: false,
        band: Default::default(),
        depth_offset: 0.0,
        ignore_fog: false,
    }
}

#[test]
fn sandbox_status_power_pulse_and_expiry_compose_without_affecting_pick_or_opacity() {
    use crate::app::skirmish::yr_sandbox_behavior::{entity, request, session};
    let mut session = session();
    let host = &mut session.host;
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/yr-sandbox/visuals.ini");
    let config = VisualConfig::compile(
        "visuals.ini",
        &std::fs::read_to_string(path).unwrap(),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let console = entity(host, "SandboxConsole");
    let tank = entity(host, "VisualTank");
    let handle = Handle(tank.to_wire());
    let mut state = StateTints::default();
    let mut packet = host.snapshot();
    state.observe(&packet, Some(&config), host);
    assert!(!state.0.contains_key(&handle));
    host.step(&[
        request(host, console, "ConsoleShield"),
        request(host, console, "ConsoleSpeed"),
        request(host, console, "ConsolePower"),
    ])
    .unwrap();
    for _ in 0..4 {
        host.step(&[]).unwrap();
    }
    packet = host.snapshot();
    packet.frame = 0;
    state.observe(&packet, Some(&config), host);
    let (color, brightness) = state.0[&handle];
    assert!((color[0] - 128.0 / 255.0).abs() < 0.0001);
    assert!((color[1] - (192.0 * 221.0 * 96.0) / (255.0 * 255.0 * 255.0)).abs() < 0.0001);
    assert!((brightness - 1.2 * 1.3 * 0.8).abs() < 0.0001);
    let mut scene = SpriteScene {
        instances: vec![sprite(handle), sprite(Handle(u64::MAX))],
    };
    state.apply(&mut scene);
    assert!((scene.instances[0].lighting[3] - brightness * 0.5).abs() < 0.0001);
    assert_eq!(scene.instances[0].lighting[..3], [0.8, 0.7, 0.6]);
    assert_eq!(scene.instances[0].opacity, 0.75);
    assert!(scene.instances[0].pickable);
    assert_eq!(scene.instances[1].tint, [1.0; 3]);
    packet.frame = 3;
    state.observe(&packet, Some(&config), host);
    assert!((state.0[&handle].1 - 1.2 * 0.8).abs() < 0.0001);
    packet.frame = 5;
    state.observe(&packet, Some(&config), host);
    assert!((state.0[&handle].1 - 1.2).abs() < 0.0001);
    for _ in 0..155 {
        host.step(&[]).unwrap();
    }
    packet = host.snapshot();
    packet.frame = 0;
    state.observe(&packet, Some(&config), host);
    assert!(
        (state.0[&handle].1 - 1.2 * 0.8).abs() < 0.0001,
        "speed expires independently"
    );
    state.observe(&packet, None, host);
    assert!(state.0.is_empty());
}

#[test]
fn native_state_tint_requires_valid_conditions_and_pulse() {
    let rules = engine_schema::compile_ini("r", "[Entity:Tank]\n[Tag:On]\n").unwrap();
    let compile = |text: &str| VisualConfig::compile("v", text, &rules.rules, &rules.symbols);
    for body in [
        "Color=FFFFFF",
        "When.Tag=Missing",
        "When.Status=Missing",
        "When.Tag=On\nBrightness=NaN",
        "When.Tag=On\nBrightness=3",
        "When.Tag=On\nPulse.Period=4",
        "When.Tag=On\nPulse.Period=4\nPulse.On=4",
        "When.Tag=On\nUnknown=1",
        "When.OwnerCounter=Missing",
    ] {
        assert!(
            compile(&format!("[StateTint:Tank:Example]\n{body}\n")).is_err(),
            "{body}"
        );
    }
    assert!(compile("[StateTint:Tank:Example]\nWhen.Tag=On\nColor=80C0FF\nBrightness=1.5\nPulse.Period=6\nPulse.On=3\n").is_ok());
}

#[test]
fn legacy_tint_and_new_tag_style_share_the_same_composition() {
    use crate::app::skirmish::yr_sandbox_behavior::{entity, session};
    let session = session();
    let host = &session.host;
    let config = VisualConfig::compile("v", "[VisualEffects:VisualTank]\nTint.Tag=VisualTank\nTint.Color=FF8080\n[StateTint:VisualTank:Extra]\nWhen.Tag=VisualTank\nColor=80FFFF\nBrightness=1.5\n", host.rules(), host.symbols()).unwrap();
    let handle = Handle(entity(host, "VisualTank").to_wire());
    let mut state = StateTints::default();
    state.observe(&host.snapshot(), Some(&config), host);
    let (color, brightness) = state.0[&handle];
    assert!((color[0] - 128.0 / 255.0).abs() < 0.0001);
    assert!((color[1] - 128.0 / 255.0).abs() < 0.0001);
    assert!((brightness - 1.5).abs() < 0.0001);
}

#[test]
fn owner_at_least_uses_the_same_counter_condition_as_layers() {
    use crate::app::skirmish::yr_sandbox_behavior::{entity, request, session};
    let mut session = session();
    let host = &mut session.host;
    let config = VisualConfig::compile("v", "[StateTint:VisualTank:Powered]\nWhen.OwnerCounter=PowerSupply\nWhen.OwnerAtLeast=PowerDemand\nColor=808080\n", host.rules(), host.symbols()).unwrap();
    let tank = Handle(entity(host, "VisualTank").to_wire());
    let console = entity(host, "SandboxConsole");
    let mut state = StateTints::default();
    state.observe(&host.snapshot(), Some(&config), host);
    assert!(state.0.contains_key(&tank));
    host.step(&[request(host, console, "ConsolePower")])
        .unwrap();
    for _ in 0..4 {
        host.step(&[]).unwrap();
    }
    state.observe(&host.snapshot(), Some(&config), host);
    assert!(!state.0.contains_key(&tank));
}

#[test]
fn reobserving_same_frame_after_reload_replaces_old_style() {
    use crate::app::skirmish::yr_sandbox_behavior::{entity, session};
    let session = session();
    let host = &session.host;
    let compile = |color: &str| {
        VisualConfig::compile(
            "v",
            &format!("[StateTint:VisualTank:Tint]\nWhen.Tag=VisualTank\nColor={color}\n"),
            host.rules(),
            host.symbols(),
        )
        .unwrap()
    };
    let packet = host.snapshot();
    let hash = host.sim().state_hash();
    let handle = Handle(entity(host, "VisualTank").to_wire());
    let mut state = StateTints::default();
    state.observe(&packet, Some(&compile("FF0000")), host);
    assert_eq!(state.0[&handle].0, [1.0, 0.0, 0.0]);
    state.observe(&packet, Some(&compile("00FF00")), host);
    assert_eq!(state.0[&handle].0, [0.0, 1.0, 0.0]);
    assert_eq!(host.sim().state_hash(), hash);
}
