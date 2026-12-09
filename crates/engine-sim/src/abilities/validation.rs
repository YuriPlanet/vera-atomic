// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ValidationContext {
    Direct,
    QueueLane,
    Weapon,
}

impl ValidationContext {
    pub(crate) fn has_trigger_binding(self) -> bool {
        self == Self::Weapon
    }
}
