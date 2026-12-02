// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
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
        logical_key(KeyCode::KeyQ, &Key::Character("a".into())),
        KeyCode::F24
    );
    assert_eq!(
        logical_key(KeyCode::KeyQ, &Key::Character("z".into())),
        KeyCode::KeyZ
    );
    assert_eq!(
        logical_key(KeyCode::Digit1, &Key::Character("!".into())),
        KeyCode::Digit1
    );
}

#[test]
fn bare_commands_ignore_modified_keys_and_guard_uses_floor_center() {
    assert!(!command_key_allowed(KeyCode::KeyD, true, false, false));
    assert!(!command_key_allowed(KeyCode::KeyZ, false, true, false));
    assert!(command_key_allowed(KeyCode::KeyG, false, false, false));
    assert!(command_key_allowed(KeyCode::Enter, false, true, false));
    assert_eq!(
        group_center(&[CellCoord { x: -4, y: 2 }, CellCoord { x: -1, y: 5 }]),
        Some(CellCoord { x: -3, y: 3 })
    );
    assert_eq!(group_center(&[]), None);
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
