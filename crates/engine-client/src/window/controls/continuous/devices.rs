// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::window::controls::{Action, CursorKind, Trigger};
use std::time::Duration;
use winit::event::MouseButton::{Back, Forward, Middle, Right};
use winit::keyboard::KeyCode;

fn key(app: &mut App, k: KeyCode) {
    let source = Trigger::Code(k);
    for state in [Pressed, Released] {
        app.device_input(source, source, state, 1., |_, _, _| false);
    }
}
fn move_to(app: &mut App, p: [f32; 2]) {
    app.cursor = p;
    if let Some(press) = app.controls.pointer.as_mut() {
        press.sample(p);
    }
    if let Some(press) = app.world_pressed.as_mut() {
        press.sample_selection(p);
    }
}
fn tap(app: &mut App, b: winit::event::MouseButton) {
    button(app, b, Pressed);
    button(app, b, Released);
}
fn wheel(app: &mut App, amount: f32) {
    let source = Trigger::Wheel(amount > 0.);
    app.device_input(source, source, Pressed, amount.abs(), |_, _, _| false);
}
fn advance(app: &mut App, seconds: f64, frames: u32) {
    let now = app.last_camera_tick;
    for i in 1..=frames {
        app.tick_camera(now + Duration::from_secs_f64(seconds * f64::from(i) / f64::from(frames)));
    }
}
#[test]
fn remapped_select_attack_and_group_follow_bound_actions_not_physical_buttons() {
    let mut app = battle();
    app.hotkeys=Hotkeys::parse("variant","[Hotkeys]\nSelectOrder=MouseBack\nAttackMove=Alt+J\nForceAttack=Ctrl+MouseForward\nAssignGroup1=Ctrl+Q\nGroup1=Alt+B\n").unwrap();
    let [x, y] = point(&app, 82, 54);
    let [u, v] = point(&app, 83, 54);
    app.cursor = [x - 6., y - 6.];
    button(&mut app, Back, Pressed);
    move_to(&mut app, [u + 6., v + 6.]);
    tap(&mut app, Right);
    button(&mut app, Back, Released);
    let team = app.selected.clone();
    assert_eq!(team.len(), 2);
    app.cursor = point(&app, 89, 54);
    tap(&mut app, Left);
    assert!(app.orders.is_empty());
    tap(&mut app, Back);
    assert!(matches!(&take_batch(&mut app)[..], [Command::Move { .. }]));
    app.control = true;
    key(&mut app, KeyCode::KeyQ);
    app.control = false;
    tap(&mut app, Right);
    assert!(app.selected.is_empty());
    app.alt = true;
    key(&mut app, KeyCode::KeyB);
    assert_eq!(app.selected, team);
    key(&mut app, KeyCode::KeyJ);
    app.alt = false;
    tap(&mut app, Back);
    assert!(matches!(
        &take_batch(&mut app)[..],
        [Command::AttackMove { .. }]
    ));
    app.control = true;
    button(&mut app, Forward, Pressed);
    app.control = false;
    assert_eq!(
        app.context_cursor(&app.display_camera.unwrap(), None),
        CursorKind::ForceAttack
    );
    button(&mut app, Forward, Released);
    assert!(matches!(
        &take_batch(&mut app)[..],
        [Command::ForceAttack { .. }]
    ));
    assert!(app.orders.is_empty());
}

#[test]
fn stationary_drag_scroll_is_clock_based_and_a_drag_never_cancels() {
    let mut app = battle();
    let team = tanks(&mut app);
    let camera = app.camera.unwrap();
    key(&mut app, KeyCode::KeyA);
    for (fps, tps) in [(30, 10), (60, 15), (144, 60)] {
        app.camera = Some(camera);
        app.tps = tps;
        app.cursor = [500., 400.];
        button(&mut app, Right, Pressed);
        move_to(&mut app, [560., 400.]);
        advance(&mut app, 2., fps * 2);
        let moved = app.camera.unwrap().center;
        assert!((moved[0] - camera.center[0] - 960.).abs() < 0.1);
        assert_eq!(moved[1], camera.center[1]);
        move_to(&mut app, [500., 400.]);
        advance(&mut app, 0.25, 30);
        button(&mut app, Right, Released);
        advance(&mut app, 0.25, 30);
        assert_eq!(app.camera.unwrap().center, moved);
        assert_eq!(app.target_mode, Some(TargetMode::AttackMove));
        assert_eq!(app.selected, team);
        assert!(app.orders.is_empty());
    }
    tap(&mut app, Right);
    assert_eq!(app.target_mode, None);
    assert_eq!(app.selected, team);
    tap(&mut app, Right);
    assert!(app.selected.is_empty());
}

#[test]
fn middle_scroll_without_motion_at_any_edge_and_capture_loss() {
    let mut app = battle();
    app.hotkeys = Hotkeys::parse(
        "variant",
        "[Hotkeys]\nScroll=MouseMiddle\n[Camera]\nScrollSpeed=200\n",
    )
    .unwrap();
    let team = tanks(&mut app);
    let start = app.camera.unwrap().center;
    for x in [0., 640., 1279.] {
        for y in [0., 400., 799.] {
            move_to(&mut app, [x, y]);
            advance(&mut app, 0.25, 20);
            assert_eq!(app.camera.unwrap().center, start);
        }
    }
    app.cursor = [500., 400.];
    button(&mut app, Middle, Pressed);
    move_to(&mut app, [500., 410.]);
    advance(&mut app, 1., 60);
    let moved = app.camera.unwrap().center;
    assert!((moved[1] - start[1] - 160.).abs() < 0.05);
    app.clear_pointer_capture();
    move_to(&mut app, [600., 600.]);
    advance(&mut app, 1., 60);
    assert_eq!(app.camera.unwrap().center, moved);
    button(&mut app, Middle, Released);
    assert_eq!(app.selected, team);
    assert!(app.orders.is_empty());
    tap(&mut app, Right);
    assert!(app.selected.is_empty());
}

#[test]
fn tiny_zoom_reverses_and_a_mid_transition_order_uses_displayed_camera() {
    let mut app = battle();
    let team = tanks(&mut app);
    let a = point(&app, 89, 54);
    app.cursor = [400., 300.];
    let camera = app.camera.unwrap();
    let anchor = camera.world(app.cursor);
    wheel(&mut app, 0.12);
    assert_eq!(app.camera.unwrap().zoom, camera.zoom);
    advance(&mut app, 0.02, 1);
    let z = app.camera.unwrap().zoom;
    assert!(z > camera.zoom && z < camera.zoom * 1.03);
    wheel(&mut app, -0.12);
    advance(&mut app, 0.02, 1);
    assert!(app.camera.unwrap().zoom < z);
    wheel(&mut app, 4.);
    advance(&mut app, 0.05, 3);
    let zoomed = app.camera.unwrap();
    assert!(zoomed.zoom > 1.1);
    let pinned = zoomed.world(app.cursor);
    for i in 0..2 {
        assert!((anchor[i] - pinned[i]).abs() < 0.001);
    }
    gesture(&mut app, a, a);
    assert_eq!(app.selected, team);
    let commands = take_batch(&mut app);
    assert!(matches!(
        &commands[..],
        [Command::Move {
            target: CellCoord { x: 89, y: 54 },
            ..
        }]
    ));
    app.display_camera = Some(zoomed);
    let b = point(&app, 85, 54);
    gesture(&mut app, b, b);
    assert!(matches!(
        &take_batch(&mut app)[..],
        [Command::Move {
            target: CellCoord { x: 85, y: 54 },
            ..
        }]
    ));
}

#[test]
fn instant_keyboard_zoom_clamps_against_the_viewport_base() {
    let mut app = battle();
    app.hotkeys = Hotkeys::parse(
        "variant",
        "[Hotkeys]\nZoomIn=Equal\nZoomOut=Minus\n[Camera]\nSmoothZoom=no\nZoomSpeed=200\n",
    )
    .unwrap();
    app.cursor = [500., 400.];
    wheel(&mut app, 1.);
    assert_eq!(app.camera.unwrap().zoom, 1.);
    key(&mut app, KeyCode::Equal);
    let zoom = app.camera.unwrap().zoom;
    assert!((zoom - 1.44).abs() < 0.001);
    advance(&mut app, 1., 60);
    assert_eq!(app.camera.unwrap().zoom, zoom);
    for _ in 0..20 {
        key(&mut app, KeyCode::Equal);
    }
    assert!((app.camera.unwrap().zoom / app.base_zoom() - 8.).abs() < 0.0001);
    for _ in 0..30 {
        key(&mut app, KeyCode::Minus);
    }
    assert!((app.camera.unwrap().zoom / app.base_zoom() - 0.05).abs() < 0.0001);
    assert_eq!(app.hotkeys.label(Action::ZoomIn), "Equal");
}

#[test]
fn stop_and_scatter_snapshot_members_at_key_down() {
    let mut app = battle();
    let first = tanks(&mut app);
    let [x, y] = point(&app, 82, 57);
    let [u, v] = point(&app, 82, 58);
    app.cursor = [u - 8., y - 6.];
    button(&mut app, Left, Pressed);
    move_to(&mut app, [x + 8., v + 6.]);
    key(&mut app, KeyCode::KeyS);
    button(&mut app, Left, Released);
    let second = app.selected.clone();
    key(&mut app, KeyCode::KeyX);
    assert!(first.is_disjoint(&second));
    assert!(
        matches!(&take_batch(&mut app)[..], [Command::Stop{entities,..}] if ids(entities)==first)
    );
    assert!(
        matches!(&take_batch(&mut app)[..], [Command::Scatter{entities,..}] if ids(entities)==second)
    );
    assert!(app.orders.is_empty());
}

#[test]
fn capture_and_typed_input_do_not_cross_into_world_actions() {
    let mut app = battle();
    let team = tanks(&mut app);
    app.cursor = point(&app, 89, 54);
    let camera = app.camera.unwrap();
    button(&mut app, Left, Pressed);
    app.toggle_diplomacy();
    button(&mut app, Left, Released);
    wheel(&mut app, 1.);
    advance(&mut app, 1., 60);
    assert_eq!(app.camera.unwrap().zoom, camera.zoom);
    app.toggle_diplomacy();
    app.hotkeys.edit();
    tap(&mut app, Left);
    assert!(app.orders.is_empty());
    assert_eq!(app.selected, team);
    app.hotkeys
        .edit_input(Trigger::Code(KeyCode::Escape), Default::default());
    app.focused = false;
    tap(&mut app, Left);
    app.focused = true;
    assert!(app.orders.is_empty());
    tap(&mut app, Left);
    assert_eq!(app.orders.len(), 1);
}

#[test]
fn after_a_tick_selection_does_not_need_a_fresh_presentation_or_another_click() {
    let mut app = battle();
    let team = tanks(&mut app);
    app.session.host.step(&[]).unwrap();
    app.frame = app.session.host.snapshot_for(LOCAL_HOUSE, None);
    for present in [false, true] {
        if present {
            app.display_frame = app.frame.clone();
            app.canvas.commit_presented(false);
        }
        let end = point(&app, 89, 54);
        gesture(&mut app, [end[0] - 6., end[1]], end);
        assert_eq!(app.selected, team);
        assert!(
            matches!(&take_batch(&mut app)[..],[Command::Move{entities,..}] if ids(entities)==team)
        );
        assert!(app.orders.is_empty());
    }
}

mod modal;
mod shortcuts;
