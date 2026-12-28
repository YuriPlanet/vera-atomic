// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn compile(s: &Section, r: &mut Reader<'_>) -> CastStepDef {
    let input = r.optional("Input");
    let origin = r.optional("CaptureOrigin");
    let capture = match r.optional("CaptureArea") {
        Some(id) if matches!(origin, Some(super::super::parse::CaptureOrigin::Previous)) => {
            CapturePlan::Previous(id)
        }
        Some(id) => CapturePlan::Selected(id),
        None => {
            if let Some(field) = s.fields.get("CaptureOrigin") {
                r.report(field, "CaptureOrigin requires CaptureArea");
            }
            CapturePlan::None
        }
    };
    if input.is_none()
        && let Some(field) = s.fields.get("CaptureArea")
    {
        r.report(field, "CaptureArea requires Input");
    }
    let auto_search_area = r.optional("AutoSearchArea");
    let auto_search_origin = r.optional("AutoSearchOrigin");
    let target_filter = r.optional("TargetFilter");
    let require_visible_status = r.optional("RequireVisibleStatus");
    if input != Some(CastInput::Entity)
        && let Some(field) = s.fields.get("RequireVisibleStatus")
    {
        r.report(field, "RequireVisibleStatus requires Input=Entity");
    }
    let effects = r.optional("Effects").unwrap_or_default();
    if !s.fields.contains_key("Input")
        && let Some(field) = s.fields.get("AutoSearchArea")
    {
        r.report(field, "AutoSearchArea requires Input");
    }
    if !s.fields.contains_key("AutoSearchArea")
        && let Some(field) = s.fields.get("AutoSearchOrigin")
    {
        r.report(field, "AutoSearchOrigin requires AutoSearchArea");
    }
    let context = r.optional("Context").unwrap_or(false);
    if context
        && (input != Some(CastInput::Entity)
            || target_filter.is_none()
            || auto_search_area.is_some())
    {
        r.report(
            &s.fields["Context"],
            "Context requires manual entity input and TargetFilter",
        );
    }
    let approach = r.optional::<StepAdmission>("Approach");
    if approach.is_some() && (input != Some(CastInput::Entity) || target_filter.is_none()) {
        r.report(
            &s.fields["Approach"],
            "Approach requires entity input and TargetFilter",
        );
    }
    let admission = if let Some(field) = s
        .fields
        .get("KnownLandTypes")
        .or_else(|| s.fields.get("SearchRadius"))
    {
        let mask = r.required("KnownLandTypes").unwrap_or_default();
        let radius = r.required::<u8>("SearchRadius").unwrap_or(0);
        if input != Some(CastInput::Cell)
            || auto_search_area.is_some()
            || radius > 16
            || approach.is_some()
        {
            r.report(
                field,
                "KnownLandTypes requires manual Input=Cell and SearchRadius=0..16",
            );
        }
        StepAdmission::KnownTerrain(mask, radius)
    } else {
        approach.unwrap_or_default()
    };
    CastStepDef {
        admission,
        context,
        input,
        capture,
        auto_search_area,
        auto_search_origin,
        target_filter,
        require_visible_status,
        effects,
    }
}
