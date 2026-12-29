// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
pub(super) fn validate(
    tables: &mut TypedTables,
    ordered: &[&Section],
    errors: &mut Vec<Diagnostic>,
) {
    if let Some((kind, idx)) = tables.invalid_spawn_effect()
        && let Some(section) = ordered.iter().filter(|s| s.kind == kind).nth(idx)
    {
        let loc = &section.location;
        errors.push(error(
            &loc.source,
            &loc.section,
            loc.line,
            "invalid flight manifest or release profile, or invalid emission template or bounds",
        ));
    }
    for (ability, section) in tables
        .abilities
        .iter()
        .zip(ordered.iter().filter(|s| s.kind == "Ability"))
    {
        if let Err(message) = ability.validate_subject(tables) {
            let loc = section
                .fields
                .get(if ability.activation.dispatch.is_some() {
                    "Dispatch"
                } else if ability.activation.grant_tag.is_some()
                    && ability.activation.subject == AbilitySubject::Entity
                {
                    "GrantTag"
                } else {
                    "Subject"
                })
                .map_or(&section.location, |f| &f.location);
            errors.push(error(&loc.source, &loc.section, loc.line, message));
        }
    }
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
        if !ability.valid_placement(&tables.queue_managers)
            || !ability.valid_track_product(&tables.entities, &tables.locomotors)
        {
            errors.push(error(
                &section.location.source,
                &section.location.section,
                section.location.line,
                if ability.exit_track().is_some() {
                    "ProductPlacement=Track requires one mobile product, a distinct non-service exit, bounded offsets and positive door ticks, polling period, samples, cost, lift divisors and contact radius. Transfer requires positive delay, no targeting steps and no PayOnCast"
                } else if ability.controlled_service(&tables.queue_managers) || ability.activation.triggers == Some(TriggerMode::VACANCY) {
                    "Service.VacancyDelay requires a Vacancy exit product without targeting, cooldown or side effects. ChargeTime requires Service.QueueVacancies"
                } else {
                    "ProductPlacement=Exit requires QueueManager.ExitOffsets. Transfer requires positive delay, one product, no targeting steps and no PayOnCast"
                },
            ));
        }
        let mut previous = None;
        for &step_id in &ability.cast_steps {
            let Some(step) = tables.cast_steps.get(step_id.0 as usize) else {
                continue;
            };
            if ((step.requires_previous() && previous.is_none())
                || !step.valid_point_binding(previous))
                && let Some(field) = section.fields.get("CastSteps")
            {
                errors.push(error(
                    &field.location.source,
                    &field.location.section,
                    field.location.line,
                    if !step.valid_point_binding(previous) {
                        "PreviousCell requires previous and current Cell inputs with CaptureOrigin=Previous; Available requires a captured group and TargetCell"
                    } else if matches!(step.capture, CapturePlan::Previous(_)) {
                        "CaptureOrigin=Previous requires an earlier CastStep with Input"
                    } else {
                        "AutoSearchOrigin=Previous requires an earlier CastStep with Input"
                    },
                ));
            }
            previous = step.input.or(previous);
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
        if let PaymentPlan::Paid { costs, .. } = &mut ability.payment {
            let field = &section.fields["Cost"].location;
            if !(1..=MAX_COSTS).contains(&costs.len()) {
                errors.push(error(
                    &field.source,
                    &field.section,
                    field.line,
                    format!("Cost expects 1..={MAX_COSTS} terms"),
                ));
                continue;
            }
            costs.sort_unstable_by_key(|c| PaymentPlan::key(c, &tables.counters));
            costs.dedup_by(|next, prev| {
                if prev.counter != next.counter {
                    return false;
                }
                if let Some(sum) = prev.amount.checked_add(next.amount) {
                    prev.amount = sum;
                } else {
                    errors.push(error(
                        &field.source,
                        &field.section,
                        field.line,
                        "Cost total overflows i64",
                    ));
                }
                true
            });
        }
        if !ability.valid_cost_scale(&tables.value_exprs, &tables.counters) {
            let loc = section
                .fields
                .get("CostScale")
                .map_or(&section.location, |f| &f.location);
            errors.push(error(&loc.source,&loc.section,loc.line,"CostScale requires a queued DuringCharge bill, positive ChargeTime and a total, owner/global price expression"));
        }
        if !ability.valid_payment(&tables.counters) {
            let loc = section
                .fields
                .get("Cost")
                .map_or(&section.location, |f| &f.location);
            errors.push(error(
                &loc.source,
                &loc.section,
                loc.line,
                "Cost counter must have House or Entity scope and a positive amount",
            ));
        }
    }
}
