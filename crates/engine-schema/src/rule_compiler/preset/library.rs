// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Validate metadata independent of any particular host or parameter values.
pub(crate) fn validate_library(sections: &Sections, errors: &mut Vec<Diagnostic>) {
    let mut mapped = BTreeSet::new();
    let mut groups = BTreeSet::new();
    for section in sections.values() {
        if matches!(section.kind.as_str(), "Preset" | "PresetCompat")
            && let Some(field) = section.fields.get("HostKinds")
        {
            match super::super::parse::list(&field.value) {
                Ok(kinds)
                    if !kinds.is_empty()
                        && kinds.iter().copied().collect::<BTreeSet<_>>().len() == kinds.len()
                        && kinds.iter().all(|kind| HOST_KINDS.contains(kind)) => {}
                _ => fail(
                    errors,
                    &field.location,
                    "HostKinds must contain distinct Entity, Ability, Effect or Locomotor names",
                ),
            }
        }
        match section.kind.as_str() {
            "Preset" => {
                let Some(arguments) =
                    metadata_list(section, "Arguments", errors, &section.location)
                else {
                    continue;
                };
                let Some(positionals) =
                    metadata_list(section, "Positional", errors, &section.location)
                else {
                    continue;
                };
                let Some(required) = metadata_list(section, "Required", errors, &section.location)
                else {
                    continue;
                };
                let allowed: BTreeSet<_> = arguments.iter().copied().collect();
                if allowed.len() != arguments.len()
                    || ["Entity", "Section", "SectionKind"]
                        .iter()
                        .any(|key| allowed.contains(key))
                    || positionals
                        .iter()
                        .chain(&required)
                        .any(|name| !allowed.contains(name))
                {
                    fail(
                        errors,
                        &section.location,
                        "invalid preset argument declaration",
                    );
                }
                for name in metadata_list(section, "Bindings", errors, &section.location)
                    .unwrap_or_default()
                {
                    if let Some(binding) =
                        sections.get(&("PresetBinding".to_owned(), name.to_owned()))
                        && let Some(field) = binding.fields.get("Value")
                        && let Err(message) = calc::binding(&field.value, section, None)
                    {
                        fail(errors, &field.location, message);
                    }
                }
                for argument in arguments {
                    if let Some(field) = section.fields.get(&format!("Type.{argument}"))
                        && !["Name", "Int", "Fixed", "Bool", "List"].contains(&field.value.as_str())
                    {
                        fail(errors, &field.location, "unknown preset argument type");
                    }
                }
            }
            "PresetSection" => {
                for key in ["Kind", "Name"] {
                    if !section.fields.contains_key(key) {
                        fail(errors, &section.location, format!("missing template {key}"));
                    }
                }
                if let Some(field) = section.fields.get("Kind")
                    && !field.value.contains("${")
                    && super::super::schema::kind(&field.value).is_none()
                {
                    fail(errors, &field.location, "invalid template Kind");
                }
            }
            "PresetBinding" => {
                for key in ["Select", "Field", "Value"] {
                    if !section.fields.contains_key(key) {
                        fail(errors, &section.location, format!("missing binding {key}"));
                    }
                }
                if let Some(field) = section.fields.get("Mode")
                    && !["Default", "Append", "Prepend"].contains(&field.value.as_str())
                {
                    fail(errors, &field.location, "invalid binding mode");
                }
            }
            "PresetCompat" => {
                let preset = get(section, "Preset").unwrap_or("");
                let Some(def) = sections.get(&("Preset".to_owned(), preset.to_owned())) else {
                    fail(
                        errors,
                        &section.location,
                        format!("unknown compatibility preset {preset}"),
                    );
                    continue;
                };
                let arguments =
                    metadata_list(def, "Arguments", errors, &def.location).unwrap_or_default();
                let kinds = |s: &Section| {
                    super::super::parse::list(get(s, "HostKinds").unwrap_or("Entity"))
                        .unwrap_or_default()
                        .into_iter()
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                };
                for host in kinds(section) {
                    if !kinds(def).contains(&host) || !groups.insert((host.clone(), preset)) {
                        fail(
                            errors,
                            &section.location,
                            format!("invalid or duplicate compatibility host {host} for {preset}"),
                        );
                    }
                    let native = super::super::schema::host_fields(&host).unwrap_or_default();
                    for (key, field) in &section.fields {
                        if matches!(key.as_str(), "HostKinds" | "Preset") {
                            continue;
                        }
                        let name = field.value.as_str();
                        if !key
                            .strip_prefix("Map.")
                            .is_some_and(|a| arguments.contains(&a))
                            || name.is_empty()
                            || name.starts_with('@')
                            || native.iter().any(|n| {
                                *n == name
                                    || n.split_once('.').is_some_and(|(prefix, _)| {
                                        name.starts_with(&format!("{prefix}."))
                                    })
                            })
                            || !mapped.insert((host.clone(), name))
                        {
                            fail(
                                errors,
                                &field.location,
                                format!(
                                    "invalid compatibility argument mapping: {host}.{name} is reserved or duplicated"
                                ),
                            );
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
