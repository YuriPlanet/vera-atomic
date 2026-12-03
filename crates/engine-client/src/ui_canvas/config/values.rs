// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::ini::{Fields, IniError, diagnostic};
use engine_schema::{RuleKind, Symbols};

pub(super) fn fail(
    source: &str,
    section: &str,
    line: usize,
    message: impl Into<String>,
) -> IniError {
    diagnostic(source, section, line, message)
}
pub(super) fn field(fields: &mut Fields, key: &str) -> Option<(usize, String)> {
    fields.remove(key)
}
pub(super) fn value(fields: &mut Fields, key: &str, default: &str) -> String {
    field(fields, key).map_or_else(|| default.to_owned(), |(_, value)| value)
}
pub(super) fn needed(
    fields: &mut Fields,
    source: &str,
    section: &str,
    at: usize,
    key: &str,
) -> Result<(usize, String), IniError> {
    let (line, value) =
        field(fields, key).ok_or_else(|| fail(source, section, at, format!("missing {key}")))?;
    if value.is_empty() {
        return Err(fail(source, section, line, format!("empty {key}")));
    }
    Ok((line, value))
}
pub(super) fn integer<T: std::str::FromStr>(
    fields: &mut Fields,
    source: &str,
    section: &str,
    key: &str,
    default: T,
) -> Result<T, IniError> {
    field(fields, key).map_or(Ok(default), |(line, value)| {
        value
            .parse()
            .map_err(|_| fail(source, section, line, format!("invalid {key}")))
    })
}
pub(super) fn boolean(
    fields: &mut Fields,
    source: &str,
    section: &str,
    key: &str,
    default: bool,
) -> Result<bool, IniError> {
    let Some((line, value)) = field(fields, key) else {
        return Ok(default);
    };
    match value.as_str() {
        "yes" | "true" | "1" => Ok(true),
        "no" | "false" | "0" => Ok(false),
        _ => Err(fail(source, section, line, format!("invalid {key}"))),
    }
}
pub(super) fn list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}
pub(super) fn tuple<T: std::str::FromStr, const N: usize>(
    raw: &str,
    source: &str,
    section: &str,
    line: usize,
    key: &str,
) -> Result<[T; N], IniError> {
    let parts: Vec<_> = raw.split(',').map(str::trim).collect();
    if parts.len() != N {
        return Err(fail(
            source,
            section,
            line,
            format!("{key} requires {N} values"),
        ));
    }
    let items = parts
        .into_iter()
        .map(|s| {
            s.parse()
                .map_err(|_| fail(source, section, line, format!("invalid {key}")))
        })
        .collect::<Result<Vec<T>, _>>()?;
    items
        .try_into()
        .map_err(|_| fail(source, section, line, format!("invalid {key}")))
}
pub(super) fn reference(
    symbols: &Symbols,
    kind: RuleKind,
    name: &str,
    source: &str,
    section: &str,
    line: usize,
) -> Result<u32, IniError> {
    symbols
        .iter()
        .find(|s| s.kind == kind && s.name == name)
        .map(|s| s.id)
        .ok_or_else(|| fail(source, section, line, format!("unknown {kind:?} {name}")))
}
pub(super) fn finish(fields: Fields, source: &str, section: &str) -> Result<(), IniError> {
    if let Some((name, (line, _))) = fields.into_iter().next() {
        return Err(fail(source, section, line, format!("unknown field {name}")));
    }
    Ok(())
}
