// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use winit::keyboard::{Key, KeyCode};
#[test]
fn control_shift_precedes_control_alt_when_both_are_held() {
    assert_eq!(
        TargetMode::control_click(false, false),
        TargetMode::ForceAttack
    );
    assert_eq!(TargetMode::control_click(false, true), TargetMode::Guard);
    assert_eq!(
        TargetMode::control_click(true, false),
        TargetMode::AttackMove
    );
    assert_eq!(
        TargetMode::control_click(true, true),
        TargetMode::AttackMove
    );
}

#[test]
fn pointer_chords_and_logical_letters_match_the_declared_defaults() {
    assert_eq!(click_chord(false, false, false), None);
    assert_eq!(click_chord(false, false, true), Some(Chord::ForceMove));
    assert_eq!(click_chord(false, true, true), None);
    assert_eq!(
        click_chord(true, false, false),
        Some(Chord::Order(TargetMode::ForceAttack))
    );
    assert_eq!(
        click_chord(true, false, true),
        Some(Chord::Order(TargetMode::Guard))
    );
    assert_eq!(
        click_chord(true, true, true),
        Some(Chord::Order(TargetMode::AttackMove))
    );
    assert_eq!(
        Hotkeys::default().resolve(KeyCode::KeyQ, &Key::Character("a".into())),
        Some(WindowKey::Action(Action::AttackMove))
    );
    assert_eq!(
        Hotkeys::default().resolve(KeyCode::KeyQ, &Key::Character("z".into())),
        Some(WindowKey::Action(Action::Route))
    );
    assert_eq!(
        Hotkeys::default().resolve(KeyCode::Digit1, &Key::Character("!".into())),
        Some(WindowKey::Group(0))
    );
}

#[test]
fn bare_commands_ignore_modified_keys_but_z_allows_modifiers() {
    assert!(!command_key_allowed(
        WindowKey::Action(Action::Deploy),
        true,
        false,
        false
    ));
    for (control, shift, alt) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (false, false, true),
        (true, true, true),
    ] {
        assert!(command_key_allowed(
            WindowKey::Action(Action::Route),
            control,
            shift,
            alt
        ));
    }
    assert!(command_key_allowed(
        WindowKey::Action(Action::Guard),
        false,
        false,
        false
    ));
    assert!(command_key_allowed(WindowKey::Enter, false, true, false));
}

#[test]
fn double_tap_prunes_stale_members_and_does_not_center_empty_groups() {
    let mut group = BTreeSet::from([Handle(1), Handle(2)]);
    assert!(group_matches_selection(
        &mut group,
        &BTreeSet::from([Handle(1), Handle(2)]),
        |id| id == Handle(2)
    ));
    assert!(!group_matches_selection(
        &mut group,
        &BTreeSet::new(),
        |_| false
    ));
    assert!(group.is_empty());
}

#[test]
fn guard_here_and_pointer_capture_are_unambiguous() {
    let unit = EntityId::from_wire(1).unwrap();
    let enemy = EntityId::from_wire(2).unwrap();
    assert!(
        matches!(attack_order(vec![unit], enemy), Some(Command::Attack { target, .. }) if target == enemy)
    );
    assert!(attack_order(vec![], enemy).is_none());
    assert!(matches!(
        guard_here(vec![unit]),
        Some(Command::Guard { target: None, .. })
    ));
    assert!(guard_here(vec![]).is_none());
    assert!(!exclusive_pointer(false, true, true, false));
    assert!(!exclusive_pointer(false, false, true, false));
    assert!(!exclusive_pointer(true, true, false, true));
    assert!(exclusive_pointer(true, false, true, false));
    let cell = CellCoord { x: 3, y: 4 };
    assert!(
        matches!(TargetMode::Guard.command(HouseId(0), vec![unit], Some(cell), None, false), Some(Command::Guard { target: Some(target), .. }) if target == cell)
    );
}

#[test]
fn right_drag_and_tool_cancel_never_dispatch_an_underlying_order() {
    for modern in [false, true] {
        for armed in [false, true] {
            assert_eq!(right_action(true, armed, modern), RightAction::Pan);
        }
        assert_eq!(right_action(false, true, modern), RightAction::CancelTool);
    }
    assert_eq!(right_action(false, false, false), RightAction::Deselect);
    assert_eq!(right_action(false, false, true), RightAction::Order);
}

#[test]
fn ordinary_click_uses_configured_order_button_and_preserves_shift_selection() {
    for (right_orders, right_button, shift, entity, patrol, expected) in [
        (false, false, false, false, false, OrdinaryClick::Context),
        (false, false, false, true, false, OrdinaryClick::Context),
        (true, false, false, true, false, OrdinaryClick::Select),
        (true, false, false, false, false, OrdinaryClick::Select),
        (false, true, false, false, false, OrdinaryClick::Cancel),
        (false, false, false, false, true, OrdinaryClick::Patrol),
        (true, false, false, false, true, OrdinaryClick::Select),
        (true, true, false, false, true, OrdinaryClick::Patrol),
        (true, true, false, true, false, OrdinaryClick::Context),
        (false, false, true, true, false, OrdinaryClick::Select),
        (true, true, true, true, false, OrdinaryClick::Ignore),
        (false, false, true, false, false, OrdinaryClick::Move),
        (true, true, true, false, false, OrdinaryClick::Move),
        (false, false, true, false, true, OrdinaryClick::Patrol),
        (true, true, true, false, true, OrdinaryClick::Patrol),
    ] {
        assert_eq!(
            ordinary_click(right_orders, right_button, shift, entity, patrol),
            expected
        );
    }
}

#[test]
fn group_modifiers_and_center_selection_follow_team_bindings() {
    assert_eq!(group_action(true, true, false, false), None);
    assert_eq!(
        group_action(false, false, false, true),
        Some(GroupAction::Center)
    );
    assert_eq!(
        group_action(false, true, false, false),
        Some(GroupAction::Add)
    );
    let mut groups = ControlGroups::default();
    let mut selected = BTreeSet::from([Handle(1), Handle(2)]);
    groups.apply(9, GroupAction::Assign, &mut selected, |_| true, |_| true);
    selected = BTreeSet::from([Handle(1), Handle(3)]);
    groups.apply(9, GroupAction::Center, &mut selected, |_| true, |_| true);
    assert_eq!(selected, BTreeSet::from([Handle(1), Handle(2), Handle(3)]));
    selected = BTreeSet::from([Handle(3)]);
    groups.apply(9, GroupAction::Center, &mut selected, |_| true, |_| true);
    assert_eq!(selected, BTreeSet::from([Handle(1), Handle(2)]));
    groups.apply(
        9,
        GroupAction::Center,
        &mut selected,
        |id| id == Handle(2),
        |_| true,
    );
    assert_eq!(selected, BTreeSet::from([Handle(2)]));
}

#[test]
fn groups_prune_stale_and_foreign_handles_on_recall() {
    let mut groups = ControlGroups::default();
    let mut selected = BTreeSet::from([Handle(1), Handle(2), Handle(3)]);
    groups.apply(0, GroupAction::Assign, &mut selected, |_| true, |_| true);
    selected.clear();
    groups.apply(
        0,
        GroupAction::Recall,
        &mut selected,
        |id| id == Handle(2),
        |_| true,
    );
    assert_eq!(selected, BTreeSet::from([Handle(2)]));
    groups.apply(0, GroupAction::Recall, &mut selected, |_| true, |_| true);
    assert_eq!(selected, BTreeSet::from([Handle(2)]));
}

#[test]
fn group_buttons_assign_recall_center_and_clear_valid_members() {
    use super::groups::group_button_action;
    let mut groups = ControlGroups::default();
    let mut selected = BTreeSet::from([Handle(1), Handle(2), Handle(3)]);
    let valid = |id| id != Handle(3);
    let action = group_button_action(&mut groups.groups[0], &selected, valid, false);
    assert_eq!(action, GroupAction::Assign);
    groups.apply(0, action, &mut selected, valid, |_| true);
    assert_eq!(groups.groups[0], BTreeSet::from([Handle(1), Handle(2)]));
    assert_eq!(
        group_button_action(&mut groups.groups[0], &selected, valid, false),
        GroupAction::Center
    );
    selected = BTreeSet::from([Handle(1)]);
    let action = group_button_action(&mut groups.groups[0], &selected, valid, false);
    assert_eq!(action, GroupAction::Recall);
    groups.apply(0, action, &mut selected, valid, |_| true);
    assert_eq!(selected, BTreeSet::from([Handle(1), Handle(2)]));
    let action = group_button_action(&mut groups.groups[0], &selected, valid, true);
    assert_eq!(action, GroupAction::Clear);
    groups.apply(0, action, &mut selected, valid, |_| true);
    assert!(groups.groups[0].is_empty());
    assert_eq!(selected, BTreeSet::from([Handle(1), Handle(2)]));
    groups.groups[0].insert(Handle(3));
    assert_eq!(
        group_button_action(&mut groups.groups[0], &selected, valid, false),
        GroupAction::Assign
    );
}

#[test]
fn group_command_names_use_digit_key_indices_and_reject_invalid_slots() {
    for digit in 0..=9 {
        let expected = if digit == 0 { 9 } else { digit - 1 };
        assert_eq!(
            command_named(&format!("Group{digit}")),
            Some(WindowKey::Group(expected))
        );
    }
    for bad in ["Group", "Group10", "Group01", "Group-1", "Groupé", "Other1"] {
        assert_eq!(command_named(bad), None, "{bad}");
    }
}
#[test]
fn empty_targeted_group_never_emits_a_command() {
    assert!(
        TargetMode::Guard
            .command(
                HouseId(0),
                vec![],
                Some(CellCoord { x: 0, y: 0 }),
                None,
                false
            )
            .is_none()
    );
}
#[test]
fn targeted_orders_preserve_entity_cell_and_append() {
    let shooter = EntityId::from_wire(1).unwrap();
    let target = EntityId::from_wire(2).unwrap();
    let cell = CellCoord { x: 3, y: 4 };
    assert!(
        matches!(TargetMode::AttackMove.command(HouseId(0), vec![shooter], Some(cell), None, true),
            Some(Command::AttackMove { target, append: true, .. }) if target == cell)
    );
    assert!(
        matches!(TargetMode::ForceAttack.command(HouseId(0), vec![shooter], None, Some(target), false),
            Some(Command::ForceAttack { target: AbilityTarget::Entity(id), .. }) if id == target)
    );
    assert!(
        matches!(TargetMode::ForceAttack.command(HouseId(0), vec![shooter], Some(cell), None, false),
            Some(Command::ForceAttack { target: AbilityTarget::Cell(pos), .. }) if pos == cell)
    );
    assert!(
        TargetMode::ForceAttack
            .command(HouseId(0), vec![shooter], None, None, false)
            .is_none()
    );
}

#[test]
fn context_cursor_and_order_classification_reject_blocked_and_unarmed_targets() {
    use crate::session::input::InputRelation::{Enemy, Owned};
    use feedback::classify_context;
    assert_eq!(
        classify_context(false, None, false, false, false, true),
        CursorKind::Select
    );
    assert_eq!(
        classify_context(true, Some(Enemy), true, true, false, true),
        CursorKind::Attack
    );
    assert_eq!(
        classify_context(true, Some(Enemy), false, true, false, true),
        CursorKind::Blocked
    );
    assert_eq!(
        classify_context(true, Some(Owned), true, true, false, true),
        CursorKind::Select
    );
    assert_eq!(
        classify_context(true, None, true, true, false, false),
        CursorKind::Blocked
    );
    assert_eq!(
        classify_context(true, None, true, true, false, true),
        CursorKind::Move
    );
    assert_eq!(
        classify_context(true, None, false, false, true, true),
        CursorKind::Rally
    );
}

#[test]
fn blueprint_pointer_requires_both_a_live_target_and_valid_footprint() {
    assert!(!feedback::placement_valid(false, false));
    assert!(!feedback::placement_valid(false, true));
    assert!(!feedback::placement_valid(true, false));
    assert!(feedback::placement_valid(true, true));
}

#[test]
fn double_click_requires_same_live_handle_and_short_interval() {
    let mut controls = ControlFeedback::default();
    let now = std::time::Instant::now();
    assert!(!controls.double_click(Handle(1), now));
    assert!(!controls.double_click(Handle(2), now));
    assert!(controls.double_click(Handle(2), now + std::time::Duration::from_millis(399)));
    assert!(!controls.double_click(Handle(2), now + std::time::Duration::from_millis(400)));
    assert!(!controls.double_click(Handle(2), now + std::time::Duration::from_millis(801)));
}

#[test]
fn force_fire_never_orders_the_clicked_member_to_shoot_itself() {
    let a = EntityId::from_wire(1).unwrap();
    let b = EntityId::from_wire(2).unwrap();
    let order =
        |members| TargetMode::ForceAttack.command(HouseId(0), members, None, Some(a), false);
    assert!(order(vec![a]).is_none());
    assert!(
        matches!(order(vec![a,b]),Some(Command::ForceAttack{entities,target:AbilityTarget::Entity(t),..})if t==a && entities==[b])
    );
}

#[test]
fn shift_queues_both_surface_and_ordinary_moves_without_changing_control_chords() {
    let target = CellCoord { x: 3, y: 5 };
    let mut commands = [
        Command::Move {
            house: LOCAL_HOUSE,
            entities: vec![],
            target,
            append: false,
        },
        Command::MoveOnSurface {
            house: LOCAL_HOUSE,
            entities: vec![],
            target: engine_map::SurfaceNode {
                cell: target,
                surface: engine_map::SurfaceId(0),
            },
            append: false,
        },
    ];
    for right in [false, true] {
        assert_eq!(
            ordinary_click(right, right, true, false, false),
            OrdinaryClick::Move
        );
        assert_eq!(
            ordinary_click(right, right, true, true, false),
            if right {
                OrdinaryClick::Ignore
            } else {
                OrdinaryClick::Select
            }
        );
    }
    assert_eq!(
        click_chord(true, true, false),
        Some(Chord::Order(TargetMode::AttackMove))
    );
    for shift in [true, false] {
        movement::set_append(&mut commands, shift);
        assert!(commands.iter().all(|command|matches!(command, Command::Move{append,..}|Command::MoveOnSurface{append,..} if *append==shift)));
    }
}

#[test]
fn group_digits_follow_assignment_clear_and_full_generation() {
    let mut groups = ControlGroups::default();
    let member = Handle(7);
    let mut selection = BTreeSet::from([member]);
    for index in 0..10 {
        groups.apply(
            index,
            GroupAction::Assign,
            &mut selection,
            |_| true,
            |_| true,
        );
        assert_eq!(groups.number(member), Some((index + 1) % 10));
        assert_eq!(groups.number(Handle(7 + (1 << 32))), None);
        groups.apply(
            index,
            GroupAction::Clear,
            &mut selection,
            |_| true,
            |_| true,
        );
        assert_eq!(groups.number(member), None);
    }
}

impl ControlGroups {
    pub(in crate::window) fn with_member(member: Handle) -> Self {
        Self::with_number(member, 8)
    }

    pub(in crate::window) fn with_number(member: Handle, index: usize) -> Self {
        let mut groups = Self::default();
        groups.apply(
            index,
            GroupAction::Assign,
            &mut BTreeSet::from([member]),
            |_| true,
            |_| true,
        );
        groups
    }
}

#[test]
fn skirmish_engineer_context_admission_and_classic_right_cancel_share_the_cast() {
    use crate::{session::SessionHost, window::canvas_cast::CanvasCast};
    use engine_map::{StaticMap, TerrainCell};
    use engine_math::SimFixed;
    use engine_sim::{HouseSetup, Position};
    use std::{collections::VecDeque, path::Path};

    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = engine_schema::RuleSources::read(&pack.join("rules.ini")).unwrap();
    let rules = engine_schema::compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let map = StaticMap::from_cells(
        (0..12)
            .flat_map(|x| {
                (0..12).map(move |y| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let spawn = |name: &str, house, x: i64| {
        let center = |x| SimFixed::from_bits((x << 32) + (1i64 << 31));
        Command::Spawn {
            template: rules.symbols.template(name).unwrap(),
            house,
            position: Position {
                x: center(x),
                y: center(4),
            },
        }
    };
    let setup = vec![
        spawn("ENGINEER", LOCAL_HOUSE, 4),
        spawn("CAOILD", HouseId(1), 8),
    ];
    let mut host = SessionHost::new(
        map,
        rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 5,
                alliance: 1,
            },
        ],
        setup,
    )
    .unwrap();
    let find = |name: &str| {
        host.sim()
            .entities()
            .find(|&id| host.sim().template(id) == host.symbols().template(name))
            .unwrap()
    };
    let (engineer, building) = (find("ENGINEER"), find("CAOILD"));
    let mut cast = CanvasCast::default();
    let mut queue = VecDeque::new();
    for cancel in [true, false] {
        let route = ordinary_click(false, false, false, true, false);
        assert_eq!(route, OrdinaryClick::Context);
        let ability = host
            .sim()
            .context_cast(LOCAL_HOUSE, engineer, building)
            .expect("target visible and permitted");
        assert_eq!(Some(ability), host.symbols().ability("CaptureBuilding"));
        let request = cast.request(&host, engineer, ability).unwrap();
        cast.aim_after_admission(building);
        let receipt = host
            .step_with_ability_receipts(std::slice::from_ref(&request))
            .unwrap()
            .single(0);
        cast.after_step(&host, Some(&request), receipt);
        cast.submit_context(&host, &mut queue);
        assert!(
            matches!(queue.front(),Some(PendingInput::CastTarget{target:AbilityTarget::Entity(target),..}) if *target==building)
        );
        if cancel {
            assert_eq!(
                right_action(false, cast.active(), false),
                RightAction::CancelTool
            );
            assert!(cast.cancel(&mut queue));
            assert!(matches!(
                queue.front(),
                Some(PendingInput::Ability(Command::CancelOperation { .. }))
            ));
        }
        let (commands, _) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
        assert!(queue.is_empty());
        host.step(&commands).unwrap();
        cast.after_step(&host, commands.first(), None);
        let mut entered = false;
        for _ in 0..160 {
            host.step(&[]).unwrap();
            cast.after_step(&host, None, None);
            let observed = host.snapshot_for(LOCAL_HOUSE, None);
            if observed.entities.iter().any(|e| {
                e.handle.0 == engineer.to_wire()
                    && (8..10).contains(&(e.x >> 32))
                    && (4..6).contains(&(e.y >> 32))
            }) {
                // The actor must cross the entrance before ownership changes.
                assert_eq!(host.sim().owner(building), Some(HouseId(1)));
                entered = true;
            }
        }
        assert_eq!(entered, !cancel);
        assert!(!cast.active());
        assert_eq!(host.sim().is_alive(engineer), cancel);
        assert_eq!(
            host.sim().owner(building),
            Some(if cancel { HouseId(1) } else { LOCAL_HOUSE })
        );
    }
}
