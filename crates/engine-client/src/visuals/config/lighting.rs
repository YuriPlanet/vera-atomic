// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Strict Atomic-authored scene lighting, independent of the source map.
use crate::{
    ini::{Fields, IniError, diagnostic},
    lighting::Lighting,
};

pub(super) fn compile(
    fields: &mut Fields,
    source: &str,
    section: &str,
) -> Result<Lighting, IniError> {
    let mut result = Lighting::default();
    let [red, green, blue] = &mut result.rgb;
    for (key, target) in [
        ("Ambient", &mut result.ambient),
        ("Red", red),
        ("Green", green),
        ("Blue", blue),
        ("Ground", &mut result.ground),
        ("Level", &mut result.level),
    ] {
        if let Some((line, value)) = fields.remove(key) {
            *target = value
                .parse::<f32>()
                .ok()
                .filter(|value| value.is_finite() && (-2.0..=2.0).contains(value))
                .ok_or_else(|| {
                    diagnostic(
                        source,
                        section,
                        line,
                        format!("{key} must be a finite value in -2..=2"),
                    )
                })?;
        }
    }
    Ok(result)
}
