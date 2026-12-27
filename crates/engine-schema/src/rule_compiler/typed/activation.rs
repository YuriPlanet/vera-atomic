// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Activation gates and dispatch policy.
use super::*;

/// The authority that owns a cast. A shared queue alone never grants an ability.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AbilitySubject {
    #[default]
    Entity,
    House,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Activation {
    pub elevation: Option<RangeElevation>,
    /// Sample once at direct admission. False bypasses the wind-up, not its effects.
    pub charge_condition: Option<ConditionOp>,
    /// Release only the ability ID on first committed effect of a player request.
    pub public_activation: bool,
    pub sustain: Option<SustainDef>,
    pub dispatch: Option<Dispatch>,
    pub subject: AbilitySubject,
    pub grant_tag: Option<TagId>,
    pub triggers: Option<TriggerMode>,
}

/// Arbitration of an explicit selection. No implicit broadcasts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Dispatch {
    All,
    Nearest,
    LeastBusy,
}
