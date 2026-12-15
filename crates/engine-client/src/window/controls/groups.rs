// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub struct ControlGroups {
    pub(super) groups: [BTreeSet<Handle>; 10],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum GroupAction {
    Assign,
    Recall,
    Add,
    Center,
    Clear,
}

pub(super) fn group_button_action(
    group: &mut BTreeSet<Handle>,
    selection: &BTreeSet<Handle>,
    valid: impl Fn(Handle) -> bool,
    right: bool,
) -> GroupAction {
    group.retain(|&entity| valid(entity));
    if right {
        GroupAction::Clear
    } else if group.is_empty() {
        GroupAction::Assign
    } else if group.iter().all(|member| selection.contains(member)) {
        GroupAction::Center
    } else {
        GroupAction::Recall
    }
}

pub(super) fn group_action(
    control: bool,
    shift: bool,
    alt: bool,
    repeat: bool,
) -> Option<GroupAction> {
    match (control, shift, alt) {
        (true, false, false) => Some(GroupAction::Assign),
        (false, true, false) => Some(GroupAction::Add),
        (false, false, true) => Some(GroupAction::Center),
        (false, false, false) if repeat => Some(GroupAction::Center),
        (false, false, false) => Some(GroupAction::Recall),
        _ => None,
    }
}

pub(super) fn group_matches_selection(
    group: &mut BTreeSet<Handle>,
    selection: &BTreeSet<Handle>,
    valid: impl Fn(Handle) -> bool,
) -> bool {
    group.retain(|&entity| valid(entity));
    !group.is_empty()
        && group
            .iter()
            .copied()
            .eq(selection.iter().copied().filter(|&entity| valid(entity)))
}

impl Default for ControlGroups {
    fn default() -> Self {
        Self {
            groups: std::array::from_fn(|_| BTreeSet::new()),
        }
    }
}
impl ControlGroups {
    pub(super) fn number(&self, handle: Handle) -> Option<usize> {
        self.groups
            .iter()
            .position(|g| g.contains(&handle))
            .map(|i| (i + 1) % 10)
    }

    pub(super) fn apply(
        &mut self,
        index: usize,
        action: GroupAction,
        selected: &mut BTreeSet<Handle>,
        valid: impl Fn(Handle) -> bool,
        movable: impl Fn(Handle) -> bool,
    ) {
        let Some(group) = self.groups.get_mut(index) else {
            return;
        };
        if action == GroupAction::Clear {
            group.clear();
            return;
        }
        if action == GroupAction::Assign {
            *group = selected.iter().copied().filter(|&id| valid(id)).collect();
            return;
        }
        selected.retain(|&id| valid(id));
        group.retain(|&id| valid(id));
        if action == GroupAction::Recall
            || (action == GroupAction::Center
                && selected
                    .first()
                    .is_some_and(|id| !group.contains(id) || !movable(*id)))
        {
            selected.clear();
        }
        selected.extend(group.iter().copied());
    }
}
