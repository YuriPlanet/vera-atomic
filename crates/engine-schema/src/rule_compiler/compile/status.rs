// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn compile(s: &Section, r: &mut Reader<'_>) -> StatusDef {
    let mut modifiers: Vec<(ModifierKind, i64)> = r.optional("Modifiers").unwrap_or_default();
    modifiers.sort_unstable_by_key(|entry| entry.0);
    if modifiers.windows(2).any(|pair| pair[0].0 == pair[1].0)
        && let Some(field) = s.fields.get("Modifiers")
    {
        r.report(field, "duplicate modifier kind");
    }
    let period: Option<u64> = r.optional("Period");
    let pulse = r.optional("Pulse");
    if s.fields.contains_key("Period") != s.fields.contains_key("Pulse") {
        r.errors.push(error(
            &s.location.source,
            &s.location.section,
            s.location.line,
            "Period and Pulse must be specified together",
        ));
    }
    if period == Some(0)
        && let Some(field) = s.fields.get("Period")
    {
        r.report(field, "Period must be positive");
    }
    let duration = r.optional::<u64>("Duration");
    if duration == Some(0)
        && let Some(field) = s.fields.get("Duration")
    {
        r.report(field, "Duration must be positive");
    }
    if s.fields.contains_key("OverridePriority")
        && !s.fields.contains_key("OverrideLocomotor")
        && let Some(field) = s.fields.get("OverridePriority")
    {
        r.report(field, "OverridePriority requires OverrideLocomotor");
    }
    let landing_facing = r.optional::<u8>("LandingFacing");
    for key in ["LandingFacing", "CancelOnMove"] {
        if let Some(field) = s.fields.get(key)
            && !s.fields.contains_key("OverrideLocomotor")
        {
            r.report(field, "landing policy requires OverrideLocomotor");
        }
    }
    if landing_facing.is_some_and(|dir| dir > 7) {
        r.report(&s.fields["LandingFacing"], "LandingFacing must be 0..7");
    }
    let follow_transform = r.optional("FollowTransform").unwrap_or_default();
    if follow_transform && s.fields.contains_key("OverrideLocomotor") {
        r.report(
            &s.fields["FollowTransform"],
            "FollowTransform cannot carry OverrideLocomotor",
        );
    }
    StatusDef {
        landing_facing,
        policy: StatusPolicy {
            follow_transform,
            visibility: visibility(r),
            block_orders: r.optional("BlockOrders").unwrap_or_default(),
            clear_orders_on_activate: r.optional("ClearOrdersOnActivate").unwrap_or_default(),
            cancel_on_move: r.optional("CancelOnMove").unwrap_or_default(),
            auto_targets: r.optional("AutoTargets"),
        },
        override_locomotor: r.optional("OverrideLocomotor"),
        override_priority: r.optional("OverridePriority").unwrap_or_default(),
        modifiers,
        duration,
        period,
        pulse,
        damage_response: r.optional("DamageResponse"),
        disable_validator: r.optional("DisableValidator"),
        remove_validator: r.optional("RemoveValidator"),
    }
}

fn visibility(r: &mut Reader<'_>) -> Option<StatusVisibility> {
    const TAG: &str = "Visibility.DetectorTag";
    const RADIUS: &str = "Visibility.DetectorRadius";
    const CASTER: &str = "Visibility.RevealToCaster";
    if ![TAG, RADIUS, CASTER]
        .iter()
        .any(|k| r.section.fields.contains_key(*k))
    {
        return None;
    }
    let detector_tag = r.required(TAG);
    let radius = r.required::<u16>(RADIUS);
    let reveal_to_caster = r.optional(CASTER).unwrap_or(false);
    if radius == Some(0) {
        r.report(
            &r.section.fields[RADIUS],
            "Visibility.DetectorRadius must be positive",
        );
    }
    Some(StatusVisibility {
        detector_tag: detector_tag?,
        radius: radius?,
        reveal_to_caster,
    })
}
