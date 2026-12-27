// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! House-level alliance and autonomous targeting policy.
use super::{parse::Reader, typed::ConditionId};
use crate::TagId;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HouseGroup {
    House,
    Alliance,
    Side,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DiplomacyDef {
    pub change_condition: Option<ConditionId>,
    pub minimum_alliances: u8,
    /// Exclude targets bearing the tag on the observed identity or its owner.
    pub auto_target_exempt_tag: Option<TagId>,
    pub auto_target_lease_delay: u32,
    pub initial_scan_spread: u8,
}

pub(super) fn compile(reader: &mut Reader<'_>) -> DiplomacyDef {
    let minimum_alliances = reader.optional::<u8>("MinimumAlliances").unwrap_or(1);
    if !(1..=32).contains(&minimum_alliances)
        && let Some(field) = reader.section.fields.get("MinimumAlliances")
    {
        reader.report(field, "MinimumAlliances requires 1..32");
    }
    DiplomacyDef {
        change_condition: reader.optional("ChangeCondition"),
        minimum_alliances,
        auto_target_exempt_tag: reader.optional("AutoTargetExemptTag"),
        auto_target_lease_delay: reader.optional("AutoTargetLeaseDelay").unwrap_or(0),
        initial_scan_spread: reader.optional("InitialScanSpread").unwrap_or(0),
    }
}
