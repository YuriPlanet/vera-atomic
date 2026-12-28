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
        Self::read_with_sources(path.as_ref()).map(|(text, _)| text)
    }

    pub fn read_with_sources(path: &Path) -> io::Result<(String, crate::ini::BundleSources)> {
        crate::ini::read_bundle_with_sources(path, MAX_CONFIG_BYTES)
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
            || !matches!(
                host.as_str(),
                "Visual"
                    | "Layer"
                    | "Sequence"
                    | "HealthBar"
                    | "Pips"
                    | "Cursor"
                    | "Emitter"
                    | "BeamVisual"
                    | "FieldVisual"
                    | "Animation"
                    | "AnimationBinding"
                    | "VisualEffects"
                    | "Illumination"
            )
            || entry.fields.is_empty()
            || entry.fields.keys().any(|k| k.starts_with('@'))
        {
            return Err(error(
                source,
                &entry.name,
                entry.line,
                "expected a named, non-recursive visual host preset with fields",
            ));
        }
        presets.insert(name.to_owned(), (host, entry.fields));
    }
    let mut remaining = MAX_CONFIG_BYTES;
    sections = expand_hosts(source, sections, &mut remaining)?;
    expand_sets(source, &mut sections, &presets, &mut remaining)?;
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

// A shared image family keeps one authored set of layers, never an alias in Rules.
fn expand_hosts(
    source: &str,
    entries: Vec<Section>,
    remaining: &mut usize,
) -> Result<Vec<Section>, IniError> {
    let mut expanded = Vec::with_capacity(entries.len());
    for entry in entries {
        let mut parts = entry.name.splitn(3, ':');
        let kind = parts.next().unwrap();
        let hosts = parts.next().unwrap_or_default();
        if !hosts.contains(',')
            || !matches!(
                kind,
                "Visual" | "Layer" | "LayerSet" | "Emitter" | "VisualEffects" | "Illumination"
            )
        {
            expanded.push(entry);
            continue;
        }
        let suffix = parts.next().map_or_else(String::new, |s| format!(":{s}"));
        let size = entry
            .fields
            .iter()
            .map(|(k, (_, v))| k.len() + v.len() + 2)
            .sum::<usize>();
        for host in hosts.split(',').map(str::trim) {
            let name = format!("{kind}:{host}{suffix}");
            *remaining = remaining
                .checked_sub(name.len() + size + 64)
                .filter(|_| !host.is_empty())
                .ok_or_else(|| {
                    error(
                        source,
                        &entry.name,
                        entry.line,
                        "invalid or oversized visual host list",
                    )
                })?;
            expanded.push(Section {
                name,
                line: entry.line,
                fields: entry.fields.clone(),
            });
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for entry in &expanded {
        if !seen.insert(&entry.name) {
            return Err(error(
                source,
                &entry.name,
                entry.line,
                "duplicate visual section after host expansion",
            ));
        }
    }
    Ok(expanded)
}

// A point expands into alternative ordinary layers. Positions are screen
// pixels from the parent origin, relative to each preset's image anchor.
fn expand_sets(
    source: &str,
    entries: &mut Vec<Section>,
    presets: &BTreeMap<String, (String, crate::ini::Fields)>,
    remaining: &mut usize,
) -> Result<(), IniError> {
    let mut out = Vec::new();
    for mut entry in entries.drain(..) {
        let Some(host) = entry.name.strip_prefix("LayerSet:") else {
            out.push(entry);
            continue;
        };
        let invalid = || {
            error(
                source,
                &entry.name,
                entry.line,
                "expected layer Presets with anchors and x,y Points separated by |",
            )
        };
        let (_, names) = entry.fields.remove("Presets").ok_or_else(invalid)?;
        let (_, points) = entry.fields.remove("Points").ok_or_else(invalid)?;
        let threshold = entry.fields.remove("When.HealthAtMost");
        let names: Vec<_> = names.split(',').map(str::trim).collect();
        if !entry.fields.is_empty() || names.len() > 64 {
            return Err(invalid());
        }
        let pair = |s: &str| -> Result<(i16, i16), IniError> {
            let (x, y) = s.split_once(',').ok_or_else(invalid)?;
            Ok((
                x.trim().parse().map_err(|_| invalid())?,
                y.trim().parse().map_err(|_| invalid())?,
            ))
        };
        for (index, point) in points.split('|').enumerate() {
            let (x, y) = pair(point)?;
            for (choice, &name) in names.iter().enumerate() {
                *remaining = remaining
                    .checked_sub(
                        host.len()
                            + name.len()
                            + 96
                            + threshold.as_ref().map_or(0, |(_, v)| v.len() + 20),
                    )
                    .ok_or_else(invalid)?;
                if index * names.len() + choice >= 64 {
                    return Err(invalid());
                }
                let (_, fields) = presets.get(name).ok_or_else(invalid)?;
                let (ax, ay) = pair(&fields.get("Anchor").ok_or_else(invalid)?.1)?;
                let anchor = format!(
                    "{},{}",
                    ax.checked_sub(x).ok_or_else(invalid)?,
                    ay.checked_sub(y).ok_or_else(invalid)?
                );
                let mut fields: crate::ini::Fields = [
                    ("@Preset", name.to_owned()),
                    ("Anchor", anchor),
                    ("When.Variant", format!("{choice},{},{index}", names.len())),
                ]
                .into_iter()
                .map(|(k, v)| (k.to_owned(), (entry.line, v)))
                .collect();
                if let Some(value) = &threshold {
                    fields.insert("When.HealthAtMost".to_owned(), value.clone());
                }
                out.push(Section {
                    name: format!("Layer:{host}_{index}_{choice}"),
                    line: entry.line,
                    fields,
                });
            }
        }
    }
    *entries = out;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_layers_expand_once_per_template() {
        let run = |body: &str| expand("v", crate::ini::sections("v", body, 32).unwrap());
        let layers = run("[Layer:A,B:Pad]\nImage=pad.shp").unwrap();
        assert_eq!(layers[1].name, "Layer:B:Pad");
        assert_eq!(layers[0].fields, layers[1].fields);
        assert!(run("[Visual:A,B]\nImage=a\n[Visual:B]\nImage=b").is_err());
        assert!(run("[Visual:A,]\nImage=a").is_err());
    }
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
