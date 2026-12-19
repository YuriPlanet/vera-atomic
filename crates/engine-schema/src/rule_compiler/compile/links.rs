// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn validate(tables: &TypedTables, ordered: &[&Section], errors: &mut Vec<Diagnostic>) {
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
