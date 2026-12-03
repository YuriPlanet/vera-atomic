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
    local.open = true;
    assert!(local.apply(Action::Pause));
    assert!(local.paused);
    assert!(local.apply(Action::Continue));
    assert!(!local.open && !local.paused);
    let mut locked = Overlay::new(ClockPolicy::FrameLocked, false);
    for action in [Action::Pause, Action::Slower, Action::Faster] {
        assert!(!locked.apply(action));
    }
    assert!(!locked.paused);
    assert!(locked.apply(Action::Help));
    assert!(locked.help);
}

#[test]
fn presentation_speed_has_four_bounded_rates() {
    let mut rate = 15;
    for expected in [20, 30, 60, 60] {
        rate = next_rate(rate, true);
        assert_eq!(rate, expected);
    }
    for expected in [30, 20, 15, 15] {
        rate = next_rate(rate, false);
        assert_eq!(rate, expected);
    }
}

#[test]
fn independent_volumes_and_mute_preserve_levels() {
    let mut menu = Overlay::new(ClockPolicy::Local, true);
    menu.apply(Action::FxMute);
    menu.apply(Action::FxDown);
    assert_eq!(
        (menu.fx, menu.fx_muted, menu.eva, menu.eva_muted),
        (90, false, 100, true)
    );
    menu.apply(Action::EvaMute);
    menu.apply(Action::EvaDown);
    menu.apply(Action::EvaDown);
    assert_eq!((menu.fx, menu.eva), (90, 80));
    for _ in 0..20 {
        menu.apply(Action::FxDown);
    }
    assert_eq!(menu.fx, 0);
    menu.apply(Action::FxMute);
    menu.apply(Action::FxMute);
    assert_eq!(menu.fx, 0);
}

#[test]
fn pointer_requires_matching_press_and_release_and_settings_is_local() {
    let size = [800.0, 600.0];
    let mut menu = Overlay::new(ClockPolicy::Local, false);
    let buttons = menu.buttons(size);
    let center = |rect: [f32; 4]| [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
    let first = center(buttons[0].1);
    let second = center(buttons[1].1);
    menu.press(size, first);
    assert_eq!(menu.release(size, second), None);
    menu.press(size, first);
    assert_eq!(menu.release(size, first), Some(Action::Continue));
    let layout = HudLayout::new([800, 600], 240, true, true);
    let rect = layout.settings.unwrap();
    assert_eq!(rect[2], size[0] - 240.0);
    assert!(settings_hit(&layout, [550.0, 10.0]));
    assert!(!settings_hit(&layout, [790.0, 10.0]));
}

#[test]
fn settings_and_world_share_pointer_ownership() {
    use winit::event::{ElementState::*, MouseButton::*};
    // A right drag owns the pointer even when the other button hits settings.
    assert_eq!(
        pointer_route(Left, Pressed, true, false, false, true),
        PointerRoute::Block
    );
    assert_eq!(
        pointer_route(Left, Released, true, false, false, true),
        PointerRoute::Block
    );
    // A world or minimap left drag also owns it.
    assert_eq!(
        pointer_route(Left, Pressed, false, true, false, true),
        PointerRoute::Block
    );
    assert_eq!(
        pointer_route(Right, Pressed, false, true, false, false),
        PointerRoute::Block
    );
    assert_eq!(
        pointer_route(Left, Released, false, true, false, true),
        PointerRoute::World
    );
    // While settings owns the left button no right event reaches the world.
    assert_eq!(
        pointer_route(Left, Pressed, false, false, false, true),
        PointerRoute::BeginSettings
    );
    assert_eq!(
        pointer_route(Right, Pressed, false, false, true, false),
        PointerRoute::Block
    );
    assert_eq!(
        pointer_route(Right, Released, false, false, true, false),
        PointerRoute::Block
    );
    assert_eq!(
        pointer_route(Left, Released, false, false, true, false),
        PointerRoute::EndSettings(false)
    );
    assert_eq!(
        pointer_route(Left, Released, false, false, true, true),
        PointerRoute::EndSettings(true)
    );
}
