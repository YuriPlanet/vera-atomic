// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Validate the shared origin and duration for a visual handoff.
use super::{Fields, IniError, array, error};

pub(super) fn offset(
    source: &str,
    section: &str,
    fields: &mut Fields,
    key: &str,
    layer: bool,
) -> Result<Option<[i32; 3]>, IniError> {
    fields
        .remove(key)
        .map(|(at, text)| {
            let [x, y, ticks] = array(source, section, at, key, &text)?;
            if layer
                || x.unsigned_abs() > 8192
                || y.unsigned_abs() > 8192
                || !(1..=255).contains(&ticks)
            {
                return Err(error(
                    source,
                    section,
                    at,
                    format!("{key} requires primary offsets within ±8192 and 1..255 ticks"),
                ));
            }
            Ok([x, y, ticks])
        })
        .transpose()
}
