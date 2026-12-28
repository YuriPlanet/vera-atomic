// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Exercise the game observer and the same tactical layer as the window.
use super::*;
use crate::window::controls::ControlGroups;
use engine_render_proto::{SensorContact, fx::Point};

fn draw(w: &mut World) -> Vec<u8> {
    w.render_focus(
        true,
        Some(selection::Focus {
            health_numbers: false,
            selected: &BTreeSet::new(),
            hover: None,
            groups: &ControlGroups::default(),
        }),
    )
}

fn projected(w: &mut World, signals: bool) -> Vec<u8> {
    w.frame = w.host.snapshot_for(PLAYER, None);
    assert_eq!(w.frame.sensor_contacts.len(), usize::from(signals));
    assert!(!w.frame.sensor_budget_exhausted);
    w.visuals
        .update_with_terrain(&w.frame, &[], &[], Some(&w.index), Some(&w.host))
        .unwrap();
    let base = w.render_scene();
    let samples = draw(w);
    if signals {
        assert!(samples != base, "authorized line was not drawn");
        let grants = std::mem::take(&mut w.frame.sensor_contacts);
        assert!(draw(w) == base, "other overlays changed");
        w.frame.sensor_contacts = grants;
    } else {
        assert!(samples == base, "line survived sensor shutdown");
    }
    samples
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_intent_lines_need_power_and_the_impact_warning_loops_all_ring_frames() {
    let mut w = World::match_view(
        "[Settings]\nSide=9\nColor=3\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "PCV",
        "PCV_Deploy",
        "YACNST",
    );
    let site = beams::place(&mut w, "NAPSIS", [4, 3]);
    w.host
        .step(&[Command::AddCounter {
            target: engine_sim::ScopeTarget::House(PLAYER),
            counter: w.host.symbols().counter("Power_Supply").unwrap(),
            delta: 200,
        }])
        .unwrap();
    let mover = beams::spawn(&mut w, "SMCV", OPPONENT, [10, 5]);
    let goal = cell(w.anchor.x + 4, w.anchor.y + 8);
    let center = cell(w.anchor.x + 6, w.anchor.y + 5);
    w.camera.center = project_cell(center.x, center.y, w.index.height(center.x, center.y));
    w.camera.center[1] -= 18.;
    w.camera.size = [640., 360.];
    w.camera.zoom = 1.25;
    w.host
        .step(&[Command::Move {
            house: OPPONENT,
            entities: vec![mover],
            target: goal,
            append: false,
        }])
        .unwrap();
    for tick in 0..24 {
        let pixels = projected(&mut w, true);
        let [SensorContact::Line { house, to, .. }] = w.frame.sensor_contacts.as_ref() else {
            panic!("missing line")
        };
        assert_eq!(*house, OPPONENT.0);
        assert_eq!(
            (to.x >> 32, to.y >> 32),
            (i64::from(goal.x), i64::from(goal.y))
        );
        capture::png("sensor", &format!("orders-{tick:02}"), [640, 360], &pixels);
        w.host.step(&[]).unwrap();
    }
    let switch = Command::RequestAbility {
        house: PLAYER,
        caster: site.into(),
        ability: w.host.symbols().ability("Structure_TogglePower").unwrap(),
    };
    w.host.step(std::slice::from_ref(&switch)).unwrap();
    let pixels = projected(&mut w, false);
    capture::png("sensor", "disabled", [640, 360], &pixels);
    w.host.step(&[switch]).unwrap();
    projected(&mut w, true);
    // Isolate the marker atlas from changing positions. Actual two-stage
    // launch, power and destruction are covered by the strategic match.
    let point = Point {
        x: (i64::from(goal.x) << 32) + (1 << 31),
        y: (i64::from(goal.y) << 32) + (1 << 31),
        z: 0,
    };
    w.frame.sensor_contacts = [SensorContact::Impact(point)].into();
    let base = w.render_scene();
    let mut images = Vec::new();
    for tick in 0..=15 {
        w.frame.frame = tick;
        let pixels = draw(&mut w);
        assert!(pixels != base, "missing ring {tick}");
        if tick == 15 {
            assert!(images[0] == pixels, "wrong loop end");
            break;
        }
        assert!(!images.contains(&pixels), "repeated ring {tick}");
        capture::png("sensor", &format!("psiwarn-{tick:02}"), [640, 360], &pixels);
        images.push(pixels);
    }
    w.frame.observer = Some(OPPONENT.0);
    assert!(draw(&mut w) == base, "grants survived observer replacement");
}
