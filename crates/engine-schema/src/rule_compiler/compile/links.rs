// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn validate(tables: &TypedTables, ordered: &[&Section], errors: &mut Vec<Diagnostic>) {
    if let Some((kind, index, reason)) = tables.invalid_effect_link()
        && let Some(section) = ordered.iter().filter(|s| s.kind == kind).nth(index)
    {
        let loc = &section.location;
        errors.push(error(&loc.source, &loc.section, loc.line, reason));
    }
    if let Some(i) = tables.invalid_reserve() {
        let loc = &ordered
            .iter()
            .filter(|s| s.kind == "Counter")
            .nth(i)
            .unwrap()
            .location;
        errors.push(error(&loc.source,&loc.section,loc.line,"invalid Reserve: require House with zero min, distinct stores, zero-based entity stocks covering capacity and unique inputs with positive prices"));
    }
    for (motion, section) in tables
        .locomotors
        .iter()
        .zip(ordered.iter().filter(|s| s.kind == "Locomotor"))
    {
        if !motion.valid_launch_link(&tables.data_links) {
            let loc = &section.location;
            errors.push(error(
                &loc.source,
                &loc.section,
                loc.line,
                "invalid launch policy: LaunchLink requires Detach, RetainQueue and 0 < LaunchDelay < Lifetime. ClimbHeight requires positive Speed, Acceleration, ClimbPitch in (0,1], InitialAim=None and no conflicting guidance",
            ));
        }
    }
    for (link, section) in tables
        .data_links
        .iter()
        .zip(ordered.iter().filter(|s| s.kind == "DataLink"))
    {
        if !link.valid_retention(&tables.queue_managers) {
            let loc = &section.location;
            errors.push(error(&loc.source, &loc.section, loc.line,
                "ReuseDelay requires RetainQueue with entity scope, no service and no transfer to unrelated sources"));
        }
    }
}

pub(super) fn reserve(r: &mut Reader<'_>) -> Option<Reserve> {
    r.section
        .fields
        .keys()
        .any(|key| key.starts_with("Reserve."))
        .then(|| Reserve {
            follow_transform: r.optional("Reserve.FollowTransform").unwrap_or_default(),
            stores: r.required("Reserve.Stores").unwrap_or_default(),
            capacity: r.required("Reserve.Capacity").unwrap_or_default(),
            items: r.required("Reserve.Items").unwrap_or_default(),
            overflow: r.optional("Reserve.Overflow").unwrap_or_default(),
        })
}

/// After reverse subscriptions and cycle checks, resolve diagnostics to the source field.
pub(super) fn validate_events(
    tables: &TypedTables,
    ordered: &[&Section],
    errors: &mut Vec<Diagnostic>,
) {
    for (section, event) in ordered
        .iter()
        .filter(|s| s.kind == "Event")
        .zip(&tables.events)
    {
        if let Err(message) = event.validate_watch(tables) {
            let l = &section.fields["Event"].location;
            errors.push(error(&l.source, &l.section, l.line, message));
        }
    }
    if let Err((kind, index, message)) = tables.validate_sustains()
        && let Some(s) = ordered.iter().filter(|s| s.kind == kind).nth(index)
    {
        let l = s
            .fields
            .get(if kind == "Event" {
                "Event"
            } else {
                "Sustain.Area"
            })
            .map_or(&s.location, |f| &f.location);
        errors.push(error(&l.source, &l.section, l.line, message));
    }
}
