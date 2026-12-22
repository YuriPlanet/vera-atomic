// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
pub(super) fn validate(
    tables: &mut TypedTables,
    ordered: &[&Section],
    errors: &mut Vec<Diagnostic>,
) {
    for (ability, section) in tables
        .abilities
        .iter_mut()
        .zip(ordered.iter().filter(|s| s.kind == "Ability"))
    {
        if !section.fields.contains_key("ProductPlacement")
            && ability.produce_entity.is_some()
            && ability
                .queue_manager
                .and_then(|id| tables.queue_managers.get(id.0 as usize))
                .is_some_and(|q| !q.exit_offsets.is_empty())
        {
            ability.product_placement = ProductPlacement::Exit {
                delay: 0,
                transfer: false,
            };
        }
        if !ability.valid_placement(&tables.queue_managers) {
            errors.push(error(
                &section.location.source,
                &section.location.section,
                section.location.line,
                "ProductPlacement=Exit requires QueueManager.ExitOffsets. Transfer requires positive delay, one product, no targeting steps and no PayOnCast",
            ));
        }
        let mut has_previous_selection = false;
        for &step_id in &ability.cast_steps {
            let Some(step) = tables.cast_steps.get(step_id.0 as usize) else {
                continue;
            };
            if step.auto_search_origin == Some(AutoSearchOrigin::Previous)
                && !has_previous_selection
                && let Some(field) = section.fields.get("CastSteps")
            {
                errors.push(error(
                    &field.location.source,
                    &field.location.section,
                    field.location.line,
                    "AutoSearchOrigin=Previous requires an earlier CastStep with Input",
                ));
            }
            has_previous_selection |= step.input.is_some();
        }
        if let Some((key, message)) = ability.invalid_timing() {
            let loc = section
                .fields
                .get(key)
                .or_else(|| section.fields.get("Burst"))
                .map_or(&section.location, |f| &f.location);
            errors.push(error(&loc.source, &loc.section, loc.line, message));
        }
        if !ability.valid_retained_birth(&tables.data_links) {
            let loc = &section.location;
            errors.push(error(
                &loc.source,
                &loc.section,
                loc.line,
                "RetainQueue requires a single linked product and the matching QueueManager",
            ));
        }
        if !ability.valid_payment(&tables.counters) {
            let loc = &section.fields["Cost"].location;
            errors.push(error(
                &loc.source,
                &loc.section,
                loc.line,
                "Cost counter must have House or Entity scope and a positive amount",
            ));
        }
    }
}
