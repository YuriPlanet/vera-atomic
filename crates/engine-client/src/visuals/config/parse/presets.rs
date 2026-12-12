// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Visual libraries are ordinary client INI sources. They never enter Rules.
use super::{MAX_CONFIG_BYTES, VisualConfig, error};
use crate::ini::{IniError, Section};
use std::{collections::BTreeMap, io, path::Path};

impl VisualConfig {
    /// Read one immutable, bounded snapshot including relative [#include] files.
    /// The entry stays first to retain authored line numbers for local edits.
    pub fn read(path: impl AsRef<Path>) -> io::Result<String> {
        let files = engine_schema::RuleSources::read(path.as_ref()).map_err(|errors| {
            let first = &errors[0];
            io::Error::new(
                io::ErrorKind::InvalidData,
                error(&first.source, &first.section, first.line, &first.message),
            )
        })?;
        let mut parts: Vec<_> = files.layers().map(|l| l.text).collect();
        parts.rotate_right(1);
        let text = parts.join("\n");
        if text.len() > MAX_CONFIG_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "visual INI exceeds size limit",
            ));
        }
        Ok(text)
    }
}

/// A single flat set of defaults per host. A declaration is never another caller.
pub(super) fn expand(source: &str, entries: Vec<Section>) -> Result<Vec<Section>, IniError> {
    let mut presets = BTreeMap::new();
    let mut sections = Vec::new();
    for mut entry in entries {
        let Some(name) = entry.name.strip_prefix("VisualPreset:") else {
            sections.push(entry);
            continue;
        };
        let Some((_, host)) = entry.fields.remove("Host") else {
            return Err(error(
                source,
                &entry.name,
                entry.line,
                "visual preset requires Host",
            ));
        };
        if name.is_empty()
            || name.trim() != name
            || !matches!(host.as_str(), "Visual" | "Layer" | "Sequence")
            || entry.fields.is_empty()
            || entry.fields.keys().any(|k| k.starts_with('@'))
        {
            return Err(error(
                source,
                &entry.name,
                entry.line,
                "expected a named, non-recursive Visual, Layer or Sequence preset with fields",
            ));
        }
        presets.insert(name.to_owned(), (host, entry.fields));
    }
    let mut remaining = MAX_CONFIG_BYTES;
    for entry in &mut sections {
        let Some((at, name)) = entry.fields.remove("@Preset") else {
            continue;
        };
        let Some((host, fields)) = presets.get(&name) else {
            return Err(error(
                source,
                &entry.name,
                at,
                format!("unknown visual preset {name}"),
            ));
        };
        let kind = entry
            .name
            .split_once(':')
            .map(|(kind, _)| kind.trim_start_matches("Optional"));
        if kind != Some(host.as_str()) {
            return Err(error(
                source,
                &entry.name,
                at,
                format!("{name} requires {host}"),
            ));
        }
        for (key, (_, value)) in fields {
            remaining = remaining
                .checked_sub(key.len() + value.len() + 2)
                .ok_or_else(|| {
                    error(
                        source,
                        &entry.name,
                        at,
                        "visual preset expansion exceeds size limit",
                    )
                })?;
            if !entry.fields.contains_key(key) {
                entry.fields.insert(key.clone(), (at, value.clone()));
            }
        }
    }
    Ok(sections)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_are_local_and_kind_checked() {
        let library = "[VisualPreset:Basic]\nHost=Visual\nShadow=yes\nPalette=unit.pal\n";
        let run = |body: &str| {
            expand(
                "v",
                crate::ini::sections("v", &format!("{library}{body}"), 32).unwrap(),
            )
        };
        let entries =
            run("[Visual:A]\n@Preset=Basic\nShadow=no\n[Visual:B]\n@Preset=Basic").unwrap();
        assert_eq!(entries[0].fields["Shadow"].1, "no");
        assert_eq!(entries[1].fields["Shadow"].1, "yes");
        assert!(run("[Layer:A:Turret]\n@Preset=Basic").is_err());
        assert!(run("[Visual:A]\n@Preset=Missing").is_err());
        assert!(run("[VisualPreset:Nested]\nHost=Visual\n@Preset=Basic").is_err());
    }
}
