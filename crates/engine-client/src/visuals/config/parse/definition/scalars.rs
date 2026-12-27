// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{IniError, error};

pub(super) fn array<const N: usize>(
    source: &str,
    section: &str,
    line: usize,
    key: &str,
    text: &str,
) -> Result<[i32; N], IniError> {
    let v = text
        .split(',')
        .map(|s| s.trim().parse::<i32>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| error(source, section, line, format!("invalid {key}")))?;
    v.try_into().map_err(|_| {
        error(
            source,
            section,
            line,
            format!("{key} requires {N} integers"),
        )
    })
}
pub(super) fn parse_alpha(
    source: &str,
    section: &str,
    line: usize,
    value: &str,
) -> Result<f32, IniError> {
    let (v, scale) = value.strip_suffix('%').map_or((value, 1.0), |v| (v, 0.01));
    let alpha = v
        .trim()
        .parse::<f32>()
        .map_err(|_| error(source, section, line, "invalid Alpha"))?
        * scale;
    if !alpha.is_finite() || !(0.0..=1.0).contains(&alpha) {
        return Err(error(
            source,
            section,
            line,
            "Alpha must be between 0 and 1",
        ));
    }
    Ok(alpha)
}
