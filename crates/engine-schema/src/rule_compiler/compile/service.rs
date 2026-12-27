// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Reader, SurfaceServiceDef};

pub(super) fn parse(r: &mut Reader<'_>) -> Option<SurfaceServiceDef> {
    if !r
        .section
        .fields
        .keys()
        .any(|key| key.starts_with("Service."))
    {
        return None;
    }
    Some(SurfaceServiceDef {
        slots: r.required("Service.Slots")?,
        start_delay: r.optional("Service.StartDelay").unwrap_or_default(),
        period: r.required("Service.Period")?,
        pulse: r.required("Service.Pulse")?,
        complete: r.required("Service.CompleteCondition")?,
    })
}
