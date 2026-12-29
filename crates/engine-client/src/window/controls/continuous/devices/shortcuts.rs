// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn four_views_store_the_displayed_point_and_recall_without_issuing_orders() {
    let mut app = battle();
    let team = tanks(&mut app);
    let views = [KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4];
    app.control = true;
    for (i, code) in views.into_iter().enumerate() {
        let point = [200. * i as f32, 50.];
        app.display_camera.as_mut().unwrap().center = point;
        key(&mut app, code);
        assert_eq!(app.controls.bookmarks[i], Some(point));
    }
    app.control = false;
    for (i, code) in views.into_iter().enumerate() {
        app.controls.follow = team.first().copied();
        key(&mut app, code);
        assert_eq!(app.camera.unwrap().center, [200. * i as f32, 50.]);
        assert!(app.controls.follow.is_none());
    }
    assert_eq!(app.selected, team);
    assert!(app.orders.is_empty());
}

#[test]
fn remapped_views_clock_and_audio_accept_pointer_chords_and_obey_frame_lock() {
    let mut app = battle();
    app.hotkeys = Hotkeys::parse(
        "keys",
        "[Hotkeys]\nView4=F8\nSetView4=Ctrl+MouseBack\n\
        Faster=Ctrl+WheelUp\nSlower=MouseMiddle\nTogglePause=F6\n\
        ToggleFxMute=F7\nToggleEvaMute=Pause",
    )
    .unwrap();
    app.cursor = point(&app, 85, 54);
    let saved = app.display_camera.unwrap().center;
    app.control = true;
    tap(&mut app, Back);
    app.control = false;
    app.camera.as_mut().unwrap().center = [0., 0.];
    key(&mut app, KeyCode::F4);
    assert_eq!(app.camera.unwrap().center, [0., 0.]);
    key(&mut app, KeyCode::F8);
    assert_eq!(app.camera.unwrap().center, saved);
    let tps = app.tps;
    assert!(app.title().contains("MouseMiddle/Ctrl+WheelUp"));
    key(&mut app, KeyCode::F7);
    key(&mut app, KeyCode::Pause);
    assert!(!app.overlay.fx_muted && !app.overlay.eva_muted);
    assert_eq!(app.tps, tps);
    assert!(!app.overlay.paused);
    key(&mut app, KeyCode::F6);
    assert!(app.overlay.paused);
    key(&mut app, KeyCode::F6);
    assert!(!app.overlay.paused);
    app.control = true;
    wheel(&mut app, 1.);
    app.control = false;
    assert_eq!(app.tps, 20);
    assert!(app.controls.zoom.is_none());
    tap(&mut app, Middle);
    assert_eq!(app.tps, tps);
    app.overlay.policy = crate::window::overlay::ClockPolicy::FrameLocked;
    key(&mut app, KeyCode::F6);
    tap(&mut app, Middle);
    app.control = true;
    wheel(&mut app, 1.);
    assert_eq!(app.tps, tps);
    assert!(!app.overlay.paused);
    assert!(app.orders.is_empty());
}

#[test]
fn message_entry_follows_the_bound_action_and_text_editing_blocks_gameplay() {
    let mut app = battle();
    app.canvas.config.comms.chat = true;
    app.hotkeys = Hotkeys::parse(
        "keys",
        "[Hotkeys]\nConfirm=Unbound\nChat=Ctrl+I\nBeaconNote=MouseBack",
    )
    .unwrap();
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Backslash);
    key(&mut app, KeyCode::Backspace);
    assert!(!app.controls.comms.editing());
    app.control = true;
    key(&mut app, KeyCode::KeyI);
    assert!(app.controls.comms.editing());
    app.control = false;
    key(&mut app, KeyCode::F7);
    key(&mut app, KeyCode::KeyA);
    assert_eq!(app.tps, 15);
    assert!(app.target_mode.is_none() && app.orders.is_empty());
}

#[test]
fn unlimited_speed_pauses_and_returns_to_fixed_without_advancing_the_session() {
    use crate::presentation::timing::{RATES, UNLIMITED};
    let mut app = battle();
    app.hotkeys = Hotkeys::parse(
        "speed.ini",
        "[Hotkeys]\nFaster=F7\nSlower=F6\nTogglePause=Pause",
    )
    .unwrap();
    let hash = app.session.host.sim().state_hash();
    let highest = *RATES.last().unwrap();
    app.set_rate(highest);
    key(&mut app, KeyCode::F7);
    assert_eq!(app.tps, UNLIMITED);
    assert!(app.tick_period.is_zero());
    key(&mut app, KeyCode::Pause);
    assert!(app.overlay.paused);
    key(&mut app, KeyCode::Pause);
    assert!(!app.overlay.paused);
    key(&mut app, KeyCode::F6);
    assert_eq!(app.tps, highest);
    assert!(!app.tick_period.is_zero());
    assert_eq!(app.session.host.sim().state_hash(), hash);
    assert!(app.orders.is_empty());
}
