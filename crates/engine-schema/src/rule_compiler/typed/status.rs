// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Override an automatic weapon's implicit relation, never an explicit filter.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum AutoTargets {
    Any,
    Ally,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StatusPolicy {
    pub cancel_on_move: bool,
    pub auto_targets: Option<AutoTargets>,
    /// Refuse new player orders without disabling effect-driven control.
    pub block_orders: bool,
    /// Keep the existing expiry and pulse deadlines across entity replacement.
    pub follow_transform: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StatusDef {
    pub override_locomotor: Option<LocomotorId>,
    pub override_priority: i32,
    /// Heading in eighth-turns for an ordered descent. None preserves heading.
    pub landing_facing: Option<u8>,
    pub policy: StatusPolicy,
    pub modifiers: Vec<(ModifierKind, i64)>,
    pub duration: Option<u64>,
    pub period: Option<u64>,
    pub pulse: Option<EventId>,
    pub damage_response: Option<EventId>,
    pub disable_validator: Option<ConditionId>,
    pub remove_validator: Option<ConditionId>,
}
