// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Exercise the window's actual press/release and queued input handlers without a GPU.
use crate::window::*;
use crate::{app::skirmish::pack, project_cell, ui_canvas::CanvasConfig};
use engine_sim::Command;
use winit::event::{ElementState::*, MouseButton::Left};

fn battle() -> App {
    battle_for("continuous-input.scene.ini")
}
fn battle_for(name: &str) -> App {
    battle_view(pack::fixture(name, ""), CellCoord { x: 85, y: 55 })
}
fn battle_view(session: ScenarioSession, focus: CellCoord) -> App {
    let host = &session.host;
    let frame = host.snapshot_for(LOCAL_HOUSE, None);
    let window_size = [1280, 800];
    let cache_stats = CacheStats::default();
    let terrain_index = TerrainIndex::new(host.terrain());
    let terrain_geometry = StaticGeometry::new(host.terrain(), &cache_stats);
    let camera = Camera {
        size: [1280., 800.],
        zoom: 1.,
        center: project_cell(focus.x, focus.y, terrain_index.height(focus.x, focus.y)),
    };
    let config = CanvasConfig::compile("ui.ini", "[UiLayouts]\nDefault=View\n[UiLayout:View]\nWidth=1280\nHeight=800\nRoots=Field\n[UiRegion:Field]\nType=Tactical\nDock=Fill\n",host.symbols()).unwrap();
    let mut canvas = hud::CanvasState::prepared(
        config,
        Default::default(),
        host,
        &BTreeSet::new(),
        window_size,
        None,
    )
    .unwrap();
    canvas.commit_presented(false);
    let now = Instant::now();
    App {
        window_size,
        display: Default::default(),
        popups: Default::default(),
        canvas,
        canvas_cast: Default::default(),
        previous_frame: frame.clone(),
        display_frame: frame.clone(),
        display_sprites: Default::default(),
        frame,
        presentation: Handoff::new(PRESENTATION_QUEUE_CAPACITY),
        audio: None,
        audio_player: None,
        audio_feedback: Default::default(),
        overlay: overlay::Overlay::new(overlay::ClockPolicy::Local, true),
        audio_started: 0,
        audio_dropped: 0,
        visuals: SceneVisuals::new(host.map().playable_bounds()),
        lighting: visuals::SceneLighting::from_map(None, None),
        terrain_shadows: Default::default(),
        shake: Default::default(),
        sidebar: None,
        minimap: None,
        dragging_minimap: false,
        visual_alpha: vec![],
        meter_colors: vec![],
        terrain_index,
        terrain_geometry,
        cache_stats,
        gpu: None,
        camera: Some(camera),
        camera_bounds: None,
        display_camera: Some(camera),
        selected: BTreeSet::new(),
        cursor: [0.; 2],
        cursor_inside: true,
        focused: true,
        world_pressed: None,
        subframe_interpolation: false,
        hotkeys: Hotkeys::parse(
            "hotkeys.ini",
            &std::fs::read_to_string(pack::scenario_file("hotkeys.ini")).unwrap(),
        )
        .unwrap(),
        formation_key: None,
        formation_locks: Default::default(),
        controls: Default::default(),
        selection_preferences: Default::default(),
        center_on_observer: false,
        debug_overlay: false,
        spawn_inputs: None,
        bug_report_pending: false,
        tactical_mode: None,
        shift: false,
        control: false,
        alt: false,
        target_mode: None,
        groups: Default::default(),
        last_group: None,
        patrol: None,
        orders: VecDeque::new(),
        next_tick: now,
        view_clock: Default::default(),
        next_redraw: now,
        last_camera_tick: now,
        tick_period: timing::tick_interval(15).unwrap(),
        tps: 15,
        frames: None,
        samples: None,
        recording: false,
        ticks: 0,
        error: None,
        reload: None,
        reload_notice: None,
        inspector: None,
        order_rejected: false,
        shown_title: None,
        session,
    }
}
fn point(app: &App, x: i32, y: i32) -> [f32; 2] {
    app.display_camera
        .unwrap()
        .screen(project_cell(x, y, app.terrain_index.height(x, y)))
}
fn button(app: &mut App, button: winit::event::MouseButton, state: winit::event::ElementState) {
    let source = controls::Trigger::Button(button);
    app.device_input(source, source, state, 1., |_, _, _| false);
}
fn gesture(app: &mut App, start: [f32; 2], end: [f32; 2]) {
    app.cursor = start;
    button(app, Left, Pressed);
    if let Some(press) = app.world_pressed.as_mut() {
        press.sample_selection(end);
    }
    app.cursor = end;
    button(app, Left, Released);
}
fn tanks(app: &mut App) -> BTreeSet<Handle> {
    let [x, y] = point(app, 82, 54);
    let [u, v] = point(app, 83, 54);
    gesture(app, [x - 6., y - 6.], [u + 6., v + 6.]);
    assert_eq!(app.selected.len(), 2);
    app.selected.clone()
}
#[test]
fn box_then_first_ground_order_preserves_units_without_redraw() {
    let mut app = battle();
    let target = point(&app, 89, 54);
    let team = tanks(&mut app);
    for [dx, dy] in [
        [0., 0.],
        [4., 0.],
        [3., 3.],
        [5., 0.],
        [6., 0.],
        [3., 4.],
        [32., 16.],
    ] {
        gesture(&mut app, [target[0] - dx, target[1] - dy], target);
        assert_eq!(app.selected, team, "second gesture {dx} x {dy}");
        assert_eq!(app.orders.len(), 1);
        let (commands, _) = app
            .orders
            .pop_front()
            .unwrap()
            .resolve(&app.session.host)
            .unwrap()
            .unwrap();
        let [
            Command::Move {
                entities,
                target,
                append: false,
                ..
            },
        ] = &commands[..]
        else {
            panic!("wrong command {commands:?}")
        };
        assert_eq!(*target, CellCoord { x: 89, y: 54 });
        assert_eq!(
            entities
                .iter()
                .map(|e| Handle(e.to_wire()))
                .collect::<BTreeSet<_>>(),
            team
        );
    }
}

fn take_batch(app: &mut App) -> Vec<Command> {
    app.orders
        .pop_front()
        .unwrap()
        .resolve(&app.session.host)
        .unwrap()
        .unwrap()
        .0
}
fn ids(entities: &[engine_sim::EntityId]) -> BTreeSet<Handle> {
    entities.iter().map(|e| Handle(e.to_wire())).collect()
}

#[test]
fn real_empty_box_and_filtered_box_are_distinct() {
    let mut app = battle();
    let team = tanks(&mut app);
    let [x, y] = point(&app, 89, 54);
    app.shift = true;
    gesture(&mut app, [x - 10., y - 6.], [x, y]);
    assert_eq!(app.selected, team);
    assert!(app.orders.is_empty());
    gesture(&mut app, [x, y], [x, y]);
    assert!(matches!(
        &take_batch(&mut app)[..],
        [Command::Move { append: true, .. }]
    ));
    app.shift = false;
    let [x, y] = point(&app, 79, 55);
    gesture(&mut app, [x - 10., y - 8.], [x + 10., y + 8.]);
    assert!(
        app.selected.is_empty(),
        "visible foreign actor is a real box, not a ground order"
    );
    assert!(app.orders.is_empty());
}

#[test]
fn sampled_box_latches_on_return_and_capture_loss_cancels_it() {
    let mut app = battle();
    let team = tanks(&mut app);
    let [x, y] = point(&app, 89, 54);
    for cancel in [false, true] {
        app.cursor = [x, y];
        button(&mut app, Left, Pressed);
        let press = app.world_pressed.as_mut().unwrap();
        press.sample_selection([x + 24., y]);
        press.sample_selection([x, y]);
        assert_eq!(press.drag_origin([x, y]), Some([x, y]));
        if cancel {
            app.clear_pointer_capture();
        }
        button(&mut app, Left, Released);
        button(&mut app, Left, Released);
        assert_eq!(app.selected, team);
        assert_eq!(app.orders.len(), usize::from(!cancel));
        app.orders.clear();
    }
}

#[test]
fn attack_move_pressed_before_or_during_click_issues_exactly_once() {
    let mut app = battle();
    let team = tanks(&mut app);
    let attack = controls::WindowKey::Action(controls::Action::AttackMove);
    for during in [false, true] {
        app.cursor = point(&app, 89, 54);
        if !during {
            app.key(attack);
        }
        button(&mut app, Left, Pressed);
        if during {
            app.key(attack);
        }
        assert_eq!(app.target_mode, Some(TargetMode::AttackMove));
        button(&mut app, Left, Released);
        assert_eq!(app.target_mode, None);
        assert_eq!(app.selected, team);
        let [
            Command::AttackMove {
                entities, target, ..
            },
        ] = &take_batch(&mut app)[..]
        else {
            panic!("attack move expected")
        };
        assert_eq!(*target, CellCoord { x: 89, y: 54 });
        assert_eq!(ids(entities), team);
        assert!(app.orders.is_empty());
    }
}

#[test]
fn consecutive_orders_capture_the_current_team_then_replay_every_tick() {
    let mut app = battle();
    app.session.host.start_recording().unwrap();
    let first = tanks(&mut app);
    let a = point(&app, 89, 54);
    gesture(&mut app, a, a);
    let [x, y] = point(&app, 82, 57);
    let [u, v] = point(&app, 82, 58);
    gesture(&mut app, [u - 6., y - 6.], [x + 6., v + 6.]);
    let second = app.selected.clone();
    assert_eq!(second.len(), 2);
    assert!(first.is_disjoint(&second));
    let b = point(&app, 85, 57);
    gesture(&mut app, b, b);
    assert_eq!(app.orders.len(), 2);
    let mut hashes = vec![];
    for (expected, cell) in [
        (first, CellCoord { x: 89, y: 54 }),
        (second, CellCoord { x: 85, y: 57 }),
    ] {
        let commands = take_batch(&mut app);
        let [
            Command::Move {
                entities, target, ..
            },
        ] = &commands[..]
        else {
            panic!("{commands:?}")
        };
        assert_eq!(ids(entities), expected);
        assert_eq!(*target, cell);
        app.session.host.step(&commands).unwrap();
        assert!(app.session.host.sim().movement_work().orders_accepted > 0);
        hashes.push(app.session.host.sim().state_hash());
    }
    for _ in 0..10 {
        app.session.host.step(&[]).unwrap();
        hashes.push(app.session.host.sim().state_hash());
    }
    let replay = app.session.host.finish_recording().unwrap();
    assert_eq!(app.session.host.verify(&replay).unwrap(), hashes);
}

mod devices;

mod missions;

mod retail;
