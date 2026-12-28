// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Drive the same focus, overlay, presentation and input entry points as a running match.
use super::*;

fn held(app: &mut App, key: KeyCode, state: winit::event::ElementState) {
    let trigger = Trigger::Code(key);
    app.device_input(trigger, trigger, state, 1., |_, _, _| false);
}

fn with_menu() -> App {
    let mut app = battle();
    let host = &app.session.host;
    let config=CanvasConfig::compile("modal.ini",
        "[UiLayouts]\nDefault=Battle\n[UiLayout:Battle]\nWidth=1280\nHeight=800\nRoots=Field,Menu\n[UiRegion:Field]\nType=Tactical\nDock=Fill\n[UiWidget:Menu]\nType=Overlay\nModal=yes\nEscape=yes\nW=440\nH=400\n",
        host.symbols()).unwrap();
    app.canvas = hud::CanvasState::prepared(
        config,
        Default::default(),
        host,
        &BTreeSet::new(),
        [1280, 800],
        None,
    )
    .unwrap();
    app.canvas.commit_presented(false);
    app
}

fn assert_released(app: &App, team: &BTreeSet<Handle>) {
    assert!(app.world_pressed.is_none());
    assert!(app.controls.pointer.is_none());
    assert!(!app.controls.type_key.active());
    assert!(app.formation_key.is_none());
    assert!(!app.dragging_minimap);
    assert!(app.orders.is_empty());
    assert_eq!(&app.selected, team);
}

#[test]
fn unrelated_keyboard_release_must_not_erase_presented_diplomacy_button() {
    let mut app = battle();
    held(&mut app, KeyCode::Tab, Pressed);
    assert!(app.controls.diplomacy);
    app.popups.presented = app.popup_draws().buttons;
    let count = app.popups.presented.len();
    assert!(count > 0);
    held(&mut app, KeyCode::Tab, Released);
    assert_eq!(app.popups.presented.len(), count);
    held(&mut app, KeyCode::Tab, Pressed);
    assert!(!app.input_dialog());
    assert!(app.popups.presented.is_empty());
}

#[test]
fn menu_allows_bound_settings_only_and_blocks_bookmarks_and_orders() {
    let mut app = with_menu();
    app.hotkeys = Hotkeys::parse("pack", "[Hotkeys]\nFaster=F8\nEditKeys=Ctrl+I").unwrap();
    let overlay = app.canvas.default_overlay().unwrap();
    app.canvas_toggle(overlay);
    app.canvas.commit_presented(false);
    key(&mut app, KeyCode::F7);
    key(&mut app, KeyCode::Pause);
    key(&mut app, KeyCode::KeyA);
    key(&mut app, KeyCode::KeyK);
    assert!(!app.hotkeys.editing());
    assert_eq!(app.target_mode, None);
    assert!(!app.overlay.paused);
    assert_eq!(app.tps, 15);
    key(&mut app, KeyCode::F8);
    assert_eq!(app.tps, 20);
    app.control = true;
    key(&mut app, KeyCode::F1);
    key(&mut app, KeyCode::KeyK);
    assert!(app.controls.bookmarks[0].is_none());
    assert!(!app.hotkeys.editing());
    key(&mut app, KeyCode::KeyI);
    assert!(app.hotkeys.editing());
    assert!(app.orders.is_empty());
}

#[test]
fn modal_menu_diplomacy_and_key_editor_forget_held_actions_on_entry() {
    let mut app = with_menu();
    let team = tanks(&mut app);
    let p = point(&app, 89, 54);
    for mode in 0..3 {
        app.cursor = p;
        held(&mut app, KeyCode::KeyT, Pressed);
        held(&mut app, KeyCode::KeyF, Pressed);
        button(&mut app, Left, Pressed);
        assert!(app.world_pressed.is_some());
        assert!(app.controls.type_key.active());
        assert!(app.formation_key.is_some());
        match mode {
            0 => {
                let overlay = app.canvas.default_overlay().unwrap();
                app.canvas_toggle(overlay);
                assert!(app.canvas.modal());
                app.canvas.commit_presented(false);
            }
            1 => {
                key(&mut app, KeyCode::Tab);
                assert!(app.controls.diplomacy);
            }
            _ => {
                app.control = true;
                key(&mut app, KeyCode::KeyK);
                app.control = false;
                assert!(app.hotkeys.editing());
            }
        }
        key(&mut app, KeyCode::KeyS);
        key(&mut app, KeyCode::KeyA);
        tap(&mut app, Right);
        assert_eq!(app.target_mode, None);
        assert_released(&app, &team);
        match mode {
            0 => {
                let id = app.canvas.escape_overlay().unwrap();
                app.canvas_toggle(id);
                assert!(!app.canvas.modal());
                tap(&mut app, Left);
                assert_released(&app, &team);
                app.canvas.commit_presented(false);
            }
            1 => key(&mut app, KeyCode::Tab),
            _ => {
                assert!(
                    app.hotkeys
                        .edit_input(Trigger::Code(KeyCode::Escape), Default::default())
                );
            }
        }
        assert!(!app.input_dialog());
        held(&mut app, KeyCode::KeyT, Released);
        held(&mut app, KeyCode::KeyF, Released);
        button(&mut app, Left, Released);
        assert_released(&app, &team);
        tap(&mut app, Left);
        assert!(
            matches!(&take_batch(&mut app)[..],[Command::Move{entities,target:CellCoord{x:89,y:54},..}] if ids(entities)==team)
        );
    }
}

#[test]
fn resize_minimize_and_lost_focus_release_without_an_order_then_accept_a_new_click() {
    let mut app = battle();
    let team = tanks(&mut app);
    for size in [[1920, 1080], [3840, 2160], [3440, 1440], [1280, 800]] {
        app.cursor = point(&app, 89, 54);
        button(&mut app, Left, Pressed);
        move_to(&mut app, [600., 400.]);
        assert!(app.world_pressed.is_some());
        app.resize_viewport([0, 0]).unwrap();
        assert!(app.display_camera.is_none());
        assert_released(&app, &team);
        app.resize_viewport(size).unwrap();
        tap(&mut app, Left);
        assert_released(&app, &team);
        app.display_camera = app.camera;
        app.canvas.commit_presented(false);
        app.cursor = point(&app, 89, 54);
        button(&mut app, Left, Pressed);
        app.focused = false;
        app.clear_pointer_capture();
        app.focused = true;
        button(&mut app, Left, Released);
        assert_released(&app, &team);
        tap(&mut app, Left);
        assert!(
            matches!(&take_batch(&mut app)[..],[Command::Move{entities,target:CellCoord{x:89,y:54},..}] if ids(entities)==team)
        );
    }
}

#[test]
fn mid_zoom_box_and_first_ground_click_use_last_presented_geometry() {
    let mut app = battle();
    app.cursor = [480., 320.];
    wheel(&mut app, 4.);
    advance(&mut app, 0.025, 2);
    app.display_camera = app.camera;
    let [x, y] = point(&app, 82, 54);
    let [u, v] = point(&app, 83, 54);
    app.cursor = [x - 7., y - 7.];
    button(&mut app, Left, Pressed);
    move_to(&mut app, [u + 7., v + 7.]);
    advance(&mut app, 0.05, 3);
    assert_ne!(app.camera.unwrap().zoom, app.display_camera.unwrap().zoom);
    button(&mut app, Left, Released);
    let team = app.selected.clone();
    assert_eq!(team.len(), 2);
    let p = point(&app, 89, 54);
    gesture(&mut app, p, p);
    assert!(
        matches!(&take_batch(&mut app)[..],[Command::Move{entities,target:CellCoord{x:89,y:54},..}] if ids(entities)==team)
    );
    app.display_camera = app.camera;
    let p = point(&app, 85, 54);
    gesture(&mut app, p, p);
    assert!(
        matches!(&take_batch(&mut app)[..],[Command::Move{entities,target:CellCoord{x:85,y:54},..}] if ids(entities)==team)
    );
    assert_released(&app, &team);
}
