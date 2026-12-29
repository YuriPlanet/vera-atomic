// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::session::SessionHost;
use engine_sim::{EntityId, HouseId};

fn affected(host: &SessionHost, id: EntityId, name: &str) -> bool {
    let status = host
        .symbols()
        .iter()
        .find(|e| e.kind == engine_schema::RuleKind::Status && e.name == name)
        .unwrap();
    host.sim().active_statuses(id).any(|id| id.0 == status.id)
}

#[test]
fn m11_left_click_dispatches_selected_passengers_without_a_second_prompt() {
    let mut app = battle_for("board.scene.ini");
    let carrier = pack::entity(&app.session.host, "SHAD");
    let passengers = tanks(&mut app);
    let point = point(&app, 87, 54);
    app.cursor = point;
    assert_eq!(
        app.context_cursor(&app.display_camera.unwrap(), Some(carrier)),
        controls::CursorKind::Skill
    );
    gesture(&mut app, point, point);
    let commands = take_batch(&mut app);
    assert!(
        matches!(&commands[..], [Command::DispatchAbility { entities, target: Some(engine_sim::AbilityTarget::Entity(id)), .. }] if *id == carrier && ids(entities) == passengers)
    );
    assert!(app.orders.is_empty() && !app.canvas_cast.active());
    let host = &mut app.session.host;
    let receipts = host.step_with_ability_receipts(&commands).unwrap();
    assert_eq!(receipts.for_command(0).len(), passengers.len());
    for _ in 0..240 {
        if host.sim().container_templates(carrier).count() == passengers.len() {
            break;
        }
        host.step(&[]).unwrap();
    }
    let aboard: Vec<_> = (0..passengers.len())
        .filter_map(|i| host.sim().seat_handle(carrier, i))
        .collect();
    assert_eq!(ids(&aboard), passengers);
}

#[test]
fn explicit_area_attack_pursues_a_visible_target_and_releases_around_the_shooter() {
    let mut app = battle_for("manual-area.scene.ini");
    let drone = pack::entity(&app.session.host, "CAOS");
    let victim = pack::entity(&app.session.host, "ENGINEER");
    let weapon = app.session.host.symbols().ability("ChaosAttack").unwrap();
    let start = app.session.host.sim().position(drone).unwrap();
    let [x, y] = point(&app, 82, 54);
    gesture(&mut app, [x - 8., y - 6.], [x + 8., y + 6.]);
    assert_eq!(app.selected, BTreeSet::from([Handle(drone.to_wire())]));
    let p = point(&app, 87, 54);
    app.cursor = p;
    assert_eq!(
        app.context_cursor(&app.display_camera.unwrap(), Some(victim)),
        controls::CursorKind::Attack
    );
    gesture(&mut app, p, p);
    let orders = take_batch(&mut app);
    assert!(
        matches!(&orders[..],[Command::Attack{entities,target,..}] if *target==victim && entities==&[drone])
    );
    let host = &mut app.session.host;
    host.step(&orders).unwrap();
    assert!(!affected(host, victim, "State_ConfusedFoot"));
    for _ in 0..180 {
        if affected(host, victim, "State_ConfusedFoot") {
            break;
        }
        host.step(&[]).unwrap();
    }
    assert!(affected(host, victim, "State_ConfusedFoot"));
    assert_ne!(host.sim().position(drone).unwrap(), start);
    let due = host.sim().ability_cooldown_until(drone, weapon).unwrap();
    assert_eq!(due, host.sim().frame() + 45);
    let receipts = host
        .step_with_ability_receipts(&[pack::request(host, drone, "ChaosAttack")])
        .unwrap();
    assert!(receipts.rejection(0).is_some());
    assert_eq!(host.sim().ability_cooldown_until(drone, weapon), Some(due));
}

#[test]
fn manual_area_attack_is_not_passive_and_losing_a_target_does_not_burn_cooldown() {
    let mut session = pack::fixture("manual-area.scene.ini", "");
    let host = &mut session.host;
    let drone = pack::entity(host, "CAOS");
    let target = pack::entity(host, "ENGINEER");
    let weapon = host.symbols().ability("ChaosAttack").unwrap();
    let order = |target| Command::Attack {
        house: LOCAL_HOUSE,
        entities: vec![drone],
        target,
    };
    host.step(&[order(target)]).unwrap();
    host.step(&[Command::Despawn { entity: target }]).unwrap();
    let near = pack::spawn_at(host, "ENGINEER", HouseId(1), CellCoord { x: 84, y: 54 });
    for _ in 0..50 {
        host.step(&[]).unwrap();
    }
    assert_eq!(host.sim().ability_cooldown_until(drone, weapon), None);
    assert!(!affected(host, near, "State_ConfusedFoot"));
    host.step(&[pack::request(host, drone, "ChaosAttack")])
        .unwrap();
    assert!(affected(host, near, "State_ConfusedFoot"));
    let due = host.sim().ability_cooldown_until(drone, weapon).unwrap();
    host.step(&[order(near)]).unwrap();
    assert_eq!(host.sim().ability_cooldown_until(drone, weapon), Some(due));
}

#[test]
fn near_attack_centers_on_the_shooter_and_never_confuses_friends() {
    let mut session = pack::fixture("manual-area.scene.ini", "");
    let host = &mut session.host;
    let drone = pack::entity(host, "CAOS");
    let initial = host.sim().position(drone).unwrap();
    let enemy = HouseId(1);
    let ahead = pack::spawn_at(host, "ENGINEER", enemy, CellCoord { x: 84, y: 54 });
    let behind = pack::spawn_at(host, "ENGINEER", enemy, CellCoord { x: 80, y: 54 });
    let friend = pack::spawn_at(host, "ENGINEER", LOCAL_HOUSE, CellCoord { x: 82, y: 53 });
    host.step(&[Command::Attack {
        house: LOCAL_HOUSE,
        entities: vec![drone],
        target: ahead,
    }])
    .unwrap();
    for _ in 0..30 {
        if affected(host, ahead, "State_ConfusedFoot") {
            break;
        }
        host.step(&[]).unwrap();
    }
    assert_eq!(host.sim().position(drone), Some(initial));
    assert!(affected(host, ahead, "State_ConfusedFoot"));
    assert!(affected(host, behind, "State_ConfusedFoot"));
    assert!(!affected(host, friend, "State_ConfusedFoot"));
}

fn base() -> App {
    let mut app = battle_for("service-orders.scene.ini");
    let host = &mut app.session.host;
    let base = pack::entity(host, "AMCV");
    host.step(&[pack::request(host, base, "AMCV_Deploy")])
        .unwrap();
    pack::place_at(host, "GAPOWR", 8, 1);
    app
}
fn present(app: &mut App) {
    app.frame = app.session.host.snapshot_for(LOCAL_HOUSE, None);
    app.display_frame = app.frame.clone();
}
#[test]
fn final_controller_disconnects_group_recall_and_clears_old_destinations() {
    let mut app = base();
    let host = &mut app.session.host;
    let first = pack::place_at(host, "GAROBO", 11, 1);
    let last = pack::place_at(host, "GAROBO", 14, 1);
    let robot = pack::spawn_at(host, "ROBO", LOCAL_HOUSE, CellCoord { x: 82, y: 56 });
    let handle = Handle(robot.to_wire());
    let linked = |host: &SessionHost| {
        host.sim()
            .visibility_access(LOCAL_HOUSE, robot, &mut 2048)
            .unwrap()
            .controllable
    };
    let go = |x| Command::Move {
        house: LOCAL_HOUSE,
        entities: vec![robot],
        target: CellCoord { x, y: 56 },
        append: false,
    };
    assert!(linked(host));
    present(&mut app);
    app.selected = BTreeSet::from([handle]);
    app.control = true;
    app.key(controls::WindowKey::Group(0));
    app.control = false;
    let host = &mut app.session.host;
    host.step(&[go(90)]).unwrap();
    for _ in 0..4 {
        host.step(&[]).unwrap();
    }
    host.step(&[pack::request(host, first, "Structure_TogglePower")])
        .unwrap();
    assert!(linked(host));
    host.step(&[pack::request(host, last, "Structure_TogglePower")])
        .unwrap();
    host.step(&[]).unwrap();
    assert!(!linked(host));
    assert!(affected(host, robot, "State_CarrierLost"));
    host.step(&[go(94)]).unwrap();
    present(&mut app);
    app.retain_controlled_selection();
    assert!(app.selected.is_empty());
    app.key(controls::WindowKey::Group(0));
    assert!(app.selected.is_empty());
    let host = &mut app.session.host;
    host.step(&[pack::request(host, first, "Structure_TogglePower")])
        .unwrap();
    // Supply changes are committed before the next status refresh.
    assert!(!linked(host));
    host.step(&[]).unwrap();
    assert!(linked(host));
    for _ in 0..30 {
        host.step(&[]).unwrap();
    }
    let parked = host.sim().position(robot).unwrap();
    assert!(parked.cell_floor().x < 86);
    for _ in 0..30 {
        host.step(&[]).unwrap();
    }
    assert_eq!(host.sim().position(robot), Some(parked));
    host.step(&[go(90)]).unwrap();
    for _ in 0..16 {
        host.step(&[]).unwrap();
    }
    assert_ne!(host.sim().position(robot), Some(parked));
}

fn audio_config(host: &SessionHost) -> crate::presentation::audio::AudioConfig {
    let text = crate::ini::read_bundle(&pack::scenario_file("audio.ini"), 1024 * 1024).unwrap();
    crate::presentation::audio::AudioConfig::compile_bound(
        "audio.ini",
        &text,
        host.symbols(),
        host.rules(),
    )
    .unwrap()
}

#[test]
fn control_sound_is_one_edge_per_change_and_disabled_selection_has_its_own_voice() {
    let mut app = base();
    let host = &mut app.session.host;
    let first = pack::place_at(host, "GAROBO", 11, 1);
    let last = pack::place_at(host, "GAROBO", 14, 1);
    let robot = pack::spawn_at(host, "ROBO", LOCAL_HOUSE, CellCoord { x: 82, y: 56 });
    app.audio = Some(crate::presentation::audio::AudioScheduler::new(
        audio_config(host),
    ));
    let mut previous = host.snapshot_for(LOCAL_HOUSE, None);
    app.audio_feedback
        .prime_initial(app.audio.as_ref().unwrap().config(), &previous, host);
    for (site, select, want) in [
        (None, false, &[][..]),
        (Some(first), false, &[]),
        (Some(last), false, &["vroboff"]),
        (None, true, &["vrobse2a"]),
        (Some(first), false, &["vrobon"]),
        (Some(last), false, &[]),
    ] {
        let mut heard = Vec::new();
        for tick in 0..3 {
            if tick == 0 && select {
                present(&mut app);
                let actor = app
                    .frame
                    .entities
                    .iter()
                    .find(|e| e.handle == Handle(robot.to_wire()))
                    .unwrap();
                let target = app
                    .display_camera
                    .unwrap()
                    .screen(crate::project_entity(actor));
                gesture(&mut app, target, target);
                assert!(app.selected.is_empty());
                assert!(app.orders.is_empty());
            }
            let host = &mut app.session.host;
            let config = app.audio.as_ref().unwrap().config();
            let command = site
                .filter(|_| tick == 0)
                .map(|id| pack::request(host, id, "Structure_TogglePower"));
            host.step(command.as_slice()).unwrap();
            let current = host.snapshot_for(LOCAL_HOUSE, Some(&previous));
            for t in app
                .audio_feedback
                .triggers(config, host, &previous, &current, &[], None)
            {
                let sample = config.sound(t.sound).unwrap().asset.as_str();
                if sample.starts_with("vrob") {
                    heard.push(sample.to_owned());
                }
            }
            previous = current;
        }
        assert_eq!(heard, want, "site={site:?}, select={select}");
    }
}

#[test]
fn selected_factory_self_click_issues_a_real_order_then_right_click_deselects() {
    let mut app = base();
    let host = &mut app.session.host;
    let _first = pack::place_at(host, "GAPILE", 11, 1);
    let second = pack::place_at(host, "GAPILE", 14, 1);
    app.sidebar = Some(
        crate::window::sidebar::WindowSidebar::load(&pack::scenario_file("sidebar.ini"), host)
            .unwrap(),
    );
    present(&mut app);
    app.selected = BTreeSet::from([Handle(second.to_wire())]);
    let p = point(&app, 94, 51);
    app.cursor = p;
    assert_eq!(
        app.context_cursor(&app.display_camera.unwrap(), Some(second)),
        controls::CursorKind::Deploy
    );
    gesture(&mut app, p, p);
    let batch = take_batch(&mut app);
    assert_eq!(
        batch,
        vec![pack::request(
            &app.session.host,
            second,
            "Factory_SetPrimary"
        )]
    );
    app.session.host.step(&batch).unwrap();
    present(&mut app);
    assert_eq!(
        app.context_cursor(&app.display_camera.unwrap(), Some(second)),
        controls::CursorKind::Select
    );
    let visuals = crate::visuals::VisualConfig::compile(
        "visuals.ini",
        &crate::visuals::VisualConfig::read(pack::scenario_file("visuals.ini")).unwrap(),
        app.session.host.rules(),
        app.session.host.symbols(),
    )
    .unwrap();
    let producer = controls::tactical::ProducerLabel::new(
        app.sidebar.as_ref().unwrap().model().selection_rules(),
        app.session.host.sim(),
        &visuals,
        1.,
    );
    let mut hud = controls::tactical::Hud {
        producer,
        health_numbers: false,
        style: visuals.tactical.as_ref().unwrap(),
        frame: &app.frame,
        groups: &app.groups,
        hidden: &BTreeSet::new(),
        clip: [0., 0., 1280., 800.],
        draws: vec![],
    };
    for entity in &app.frame.entities {
        let start = hud.draws.len();
        hud.producer_label(entity, p);
        assert_eq!(
            hud.draws.len() > start,
            entity.handle == Handle(second.to_wire())
        );
    }
    assert!(
        hud.draws
            .iter()
            .any(|d| matches!(d,crate::sidebar::SidebarDraw::ClippedText{text,..} if text=="主厂"))
    );
    button(&mut app, winit::event::MouseButton::Right, Pressed);
    button(&mut app, winit::event::MouseButton::Right, Released);
    assert!(app.selected.is_empty());
}

#[test]
fn preferred_producer_and_accepted_rally_use_separate_eva_reports() {
    use crate::window::audio::AudioFeedback;
    let mut app = base();
    let host = &mut app.session.host;
    let factory = pack::place_at(host, "GAPILE", 11, 1);
    let yard = pack::entity(host, "GACNST");
    host.enable_presentation();
    let config = audio_config(host);
    use crate::presentation::audio::AudioEvent;
    let selected = AudioEvent::Notice(host.symbols().tag("Factory_ProducerChosen").unwrap().0);
    let template = host.symbols().template("GAPILE").unwrap().0;
    let origin = engine_render_proto::fx::Point { x: 0, y: 0, z: 0 };
    for (event, suffix) in [(selected, "055"), (AudioEvent::RallyPoint, "100")] {
        for side in 0..=9 {
            let prefix = match side {
                0..=4 => "ceva",
                5..=8 => "csof",
                _ => "cyur",
            };
            let trigger = config
                .trigger_for_side(event, Some(template), Some(side), 0, 0, origin)
                .unwrap();
            assert_eq!(
                config.sound(trigger.sound).unwrap().asset,
                format!("{prefix}{suffix}")
            );
        }
    }
    let mut feedback = AudioFeedback::default();
    let mut previous = host.snapshot_for(LOCAL_HOUSE, None);
    feedback.prime_initial(&config, &previous, host);
    let rally = |factory, target| Command::SetRallyPoint {
        house: LOCAL_HOUSE,
        factories: vec![factory],
        target,
    };
    for (command, want) in [
        (
            pack::request(host, factory, "Factory_SetPrimary"),
            Some("ceva055"),
        ),
        (pack::request(host, factory, "Factory_SetPrimary"), None),
        (rally(factory, pack::map_cell(12, 6)), Some("ceva100")),
        (rally(yard, pack::map_cell(11, 6)), None),
        (rally(factory, CellCoord { x: -1, y: -1 }), None),
    ] {
        let receipt = host
            .step_with_ability_receipts(std::slice::from_ref(&command))
            .unwrap();
        feedback.submitted(host, &previous, &command, receipt.rejection(0));
        let current = host.snapshot_for(LOCAL_HOUSE, Some(&previous));
        let reports = feedback
            .triggers(
                &config,
                host,
                &previous,
                &current,
                &current.transient_fx.cues,
                None,
            )
            .iter()
            .map(|t| config.sound(t.sound).unwrap().asset.as_str())
            .filter(|a| matches!(*a, "ceva055" | "ceva100"))
            .collect::<Vec<_>>();
        assert_eq!(reports, want.as_slice(), "{command:?}");
        previous = current;
    }
}
