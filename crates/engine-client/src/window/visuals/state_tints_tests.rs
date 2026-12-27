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
        color_mask: [0; 3],
        ignore_fog: false,
    }
}

#[test]
fn skirmish_status_power_pulse_and_expiry_compose_without_affecting_pick_or_opacity() {
    use crate::app::skirmish::pack::{entity, feedback_session, feedback_visuals, request};
    let mut session = feedback_session();
    let host = &mut session.host;
    let config = feedback_visuals(host);
    let tank = entity(host, "MTNK");
    let handle = Handle(tank.to_wire());
    let mut state = StateTints::default();
    let mut packet = host.snapshot();
    state.observe(&packet, Some(&config), host);
    assert!(!state.values.contains_key(&handle));
    host.step(&[
        request(host, tank, "Ability_TestProtection"),
        request(host, tank, "Ability_TestHaste"),
        engine_sim::Command::AddCounter {
            target: engine_sim::ScopeTarget::House(engine_sim::HouseId(0)),
            counter: host.symbols().counter("Power_Demand").unwrap(),
            delta: 1,
        },
    ])
    .unwrap();
    for _ in 0..4 {
        host.step(&[]).unwrap();
    }
    packet = host.snapshot();
    packet.frame = 0;
    state.observe(&packet, Some(&config), host);
    let ObservedTint {
        color, brightness, ..
    } = state.values[&handle];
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
    assert!((state.values[&handle].brightness - 1.2 * 0.8).abs() < 0.0001);
    packet.frame = 5;
    state.observe(&packet, Some(&config), host);
    assert!((state.values[&handle].brightness - 1.2).abs() < 0.0001);
    for _ in 0..155 {
        host.step(&[]).unwrap();
    }
    packet = host.snapshot();
    packet.frame = 0;
    state.observe(&packet, Some(&config), host);
    assert!(
        (state.values[&handle].brightness - 1.2 * 0.8).abs() < 0.0001,
        "speed expires independently"
    );
    state.observe(&packet, None, host);
    assert!(state.values.is_empty());
}

#[test]
fn stock_protection_curves_add_light_until_the_observed_status_expires() {
    use crate::app::skirmish::pack::{entity, feedback_session, feedback_visuals, request};

    let mut session = feedback_session();
    let host = &mut session.host;
    let config = feedback_visuals(host);
    let tank = entity(host, "MTNK");
    let handle = Handle(tank.to_wire());
    let mut state = StateTints::default();
    for (ability, status, age, scale, offset) in [
        ("Ability_TestCurtainTint", "State_IronCurtain", 30, 0.2, 0.5),
        ("Ability_TestBarrierTint", "State_ForceShield", 10, 1.6, 0.3),
    ] {
        let id = host
            .symbols()
            .iter()
            .find(|s| s.kind == engine_schema::RuleKind::Status && s.name == status)
            .unwrap()
            .id;
        let id = engine_schema::StatusId(id);
        host.step(&[request(host, tank, ability)]).unwrap();
        let (left, total) = host.sim().observe_status_remaining(tank, id).unwrap();
        for _ in total - left..age {
            host.step(&[]).unwrap();
        }
        let hash = host.sim().state_hash();
        let mut frame = host.snapshot();
        state.observe(&frame, Some(&config), host);
        let mut live = sprite(handle);
        state.snapshot(handle).apply(&mut live);
        assert!(
            (live.lighting[3] - (0.5 * scale + offset)).abs() < 0.0001,
            "{status}"
        );
        frame.entities.retain(|e| e.handle != handle);
        state.observe(&frame, Some(&config), host);
        assert!(!state.values.contains_key(&handle));
        assert_eq!(hash, host.sim().state_hash());
        for _ in age..=total {
            host.step(&[]).unwrap();
        }
        state.observe(&host.snapshot(), Some(&config), host);
        assert!(!state.values.contains_key(&handle));
    }
}

#[test]
fn native_state_tint_requires_valid_conditions_and_pulse() {
    let rules = engine_schema::compile_ini("r", "[Entity:Tank]\n[Tag:On]\n").unwrap();
    let compile = |text: &str| VisualConfig::compile("v", text, &rules.rules, &rules.symbols);
    for body in [
        "Color=FFFFFF",
        "When.Tag=Missing",
        "When.Status=Missing",
        "When.Tag=On\nPauseAnimations=yes",
        "When.Tag=On\nPauseAnimations=invalid",
        "When.Tag=On\nPauseOpacity=0.5",
        "When.Tag=On\nBrightness=NaN",
        "When.Tag=On\nBrightness=3",
        "When.Tag=On\nPulse.Period=4",
        "When.Tag=On\nPulse.Period=4\nPulse.On=4",
        "When.Tag=On\nUnknown=1",
        "When.Tag=On\nBrightnessOffset=NaN",
        "When.Tag=On\nBrightnessOffset=-2.001",
        "When.Tag=On\nBrightnessOffset=2.001",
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
    use crate::app::skirmish::pack::{entity, session};
    let session = session();
    let host = &session.host;
    let config = VisualConfig::compile("v", "[VisualEffects:MTNK]\nTint.Tag=MTNK\nTint.Color=FF8080\n[StateTint:MTNK:Extra]\nWhen.Tag=MTNK\nColor=80FFFF\nBrightness=1.5\n", host.rules(), host.symbols()).unwrap();
    let handle = Handle(entity(host, "MTNK").to_wire());
    let mut state = StateTints::default();
    state.observe(&host.snapshot(), Some(&config), host);
    let ObservedTint {
        color, brightness, ..
    } = state.values[&handle];
    assert!((color[0] - 128.0 / 255.0).abs() < 0.0001);
    assert!((color[1] - 128.0 / 255.0).abs() < 0.0001);
    assert!((brightness - 1.5).abs() < 0.0001);
}

#[test]
fn static_and_pulsing_tints_share_one_bounded_additive_correction() {
    use crate::app::skirmish::pack::{entity, session};
    let session = session();
    let host = &session.host;
    let config = VisualConfig::compile(
        "v",
        "\
[StateTint:MTNK:Dark]\nWhen.Tag=MTNK\nBrightness=0.5\nBrightnessOffset=-0.1\n\
[StateTint:MTNK:Light]\nWhen.Tag=MTNK\nBrightnessOffset=0.5\nPulse.Period=4\nPulse.On=2\n",
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let handle = Handle(entity(host, "MTNK").to_wire());
    let mut state = StateTints::default();
    let mut packet = host.snapshot();
    for (tick, expected) in [(0, 0.65), (2, 0.15), (4, 0.65)] {
        packet.frame = tick;
        state.observe(&packet, Some(&config), host);
        let mut s = sprite(handle);
        state.snapshot(handle).apply(&mut s);
        assert!((s.lighting[3] - expected).abs() < 0.0001);
    }
    for (scale, offset, expected) in [(2., 0.5, 2.), (0.1, -0.3, 0.)] {
        let mut s = sprite(handle);
        s.lighting[3] = 1.5;
        ObservedTint {
            color: [1.; 3],
            brightness: scale,
            offset,
        }
        .apply(&mut s);
        assert_eq!(s.lighting[3], expected);
    }
}

#[test]
fn owner_at_least_uses_the_same_counter_condition_as_layers() {
    use crate::app::skirmish::pack::{entity, session};
    let mut session = session();
    let host = &mut session.host;
    let config = VisualConfig::compile("v", "[StateTint:MTNK:Powered]\nWhen.OwnerCounter=Power_Supply\nWhen.OwnerAtLeast=Power_Demand\nColor=808080\n", host.rules(), host.symbols()).unwrap();
    let tank = Handle(entity(host, "MTNK").to_wire());
    let mut state = StateTints::default();
    state.observe(&host.snapshot(), Some(&config), host);
    assert!(state.values.contains_key(&tank));
    host.step(&[engine_sim::Command::AddCounter {
        target: engine_sim::ScopeTarget::House(engine_sim::HouseId(0)),
        counter: host.symbols().counter("Power_Demand").unwrap(),
        delta: 1,
    }])
    .unwrap();
    for _ in 0..4 {
        host.step(&[]).unwrap();
    }
    state.observe(&host.snapshot(), Some(&config), host);
    assert!(!state.values.contains_key(&tank));
}

#[test]
fn reobserving_same_frame_after_reload_replaces_old_style() {
    use crate::app::skirmish::pack::{entity, session};
    let session = session();
    let host = &session.host;
    let compile = |color: &str| {
        VisualConfig::compile(
            "v",
            &format!("[StateTint:MTNK:Tint]\nWhen.Tag=MTNK\nColor={color}\n"),
            host.rules(),
            host.symbols(),
        )
        .unwrap()
    };
    let packet = host.snapshot();
    let hash = host.sim().state_hash();
    let handle = Handle(entity(host, "MTNK").to_wire());
    let mut state = StateTints::default();
    state.observe(&packet, Some(&compile("FF0000")), host);
    assert_eq!(state.values[&handle].color, [1.0, 0.0, 0.0]);
    state.observe(&packet, Some(&compile("00FF00")), host);
    assert_eq!(state.values[&handle].color, [0.0, 1.0, 0.0]);
    assert_eq!(host.sim().state_hash(), hash);
}
