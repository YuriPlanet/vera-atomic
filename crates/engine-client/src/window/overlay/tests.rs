// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn escape_prioritizes_open_overlay_notice_and_active_tool() {
    assert_eq!(escape_route(true, true, true), EscapeRoute::Close);
    assert_eq!(escape_route(false, true, true), EscapeRoute::DismissNotice);
    assert_eq!(escape_route(false, false, true), EscapeRoute::CancelTool);
    assert_eq!(escape_route(false, false, false), EscapeRoute::Open);
}

#[test]
fn pause_continue_and_frame_locked_controls() {
    let mut local = Overlay::new(ClockPolicy::Local, false);
    assert!(local.apply(Action::Pause));
    assert!(local.paused);
    assert!(local.apply(Action::Continue));
    assert!(!local.paused);
    let mut locked = Overlay::new(ClockPolicy::FrameLocked, false);
    for action in [Action::Pause, Action::Slower, Action::Faster] {
        assert!(!locked.apply(action));
    }
    assert!(!locked.paused);
    assert!(locked.apply(Action::Help));
    assert!(locked.help);
}

#[test]
fn presentation_speed_steps_between_fixed_and_unlimited() {
    use crate::presentation::timing::UNLIMITED;
    let mut rate = 15;
    for expected in [20, 30, 60, UNLIMITED, UNLIMITED] {
        rate = next_rate(rate, true);
        assert_eq!(rate, expected);
    }
    for expected in [60, 30, 20, 15, 12, 10, 10] {
        rate = next_rate(rate, false);
        assert_eq!(rate, expected);
    }
}

#[test]
fn independent_volumes_and_mute_preserve_levels() {
    let mut menu = Overlay::new(ClockPolicy::Local, true);
    menu.apply(Action::FxMute);
    menu.fx = 90;
    assert_eq!(
        (menu.fx, menu.fx_muted, menu.eva, menu.eva_muted),
        (90, false, 100, true)
    );
    menu.apply(Action::EvaMute);
    menu.eva = menu.eva.saturating_sub(10);
    menu.eva = menu.eva.saturating_sub(10);
    assert_eq!((menu.fx, menu.eva), (90, 80));
    for _ in 0..20 {
        menu.fx = menu.fx.saturating_sub(10);
    }
    assert_eq!(menu.fx, 0);
    menu.apply(Action::FxMute);
    menu.apply(Action::FxMute);
    assert_eq!(menu.fx, 0);
}
