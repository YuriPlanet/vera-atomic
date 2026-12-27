// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn hosts(section: &Section) -> Vec<String> {
    super::super::parse::list(get(section, "HostKinds").unwrap_or("Entity"))
        .unwrap_or_default()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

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
                        && kinds
                            .iter()
                            .all(|kind| super::super::schema::host_fields(kind).is_some()) => {}
                _ => fail(
                    errors,
                    &field.location,
                    "HostKinds requires distinct native preset hosts",
                ),
            }
        }
        match section.kind.as_str() {
            "Preset" => {
                for binding in get(section, "Bindings")
                    .and_then(|s| super::super::parse::list(s).ok())
                    .unwrap_or_default()
                {
                    let Some(def) = sections.get(&("PresetBinding".into(), binding.to_owned()))
                    else {
                        continue;
                    };
                    let Some(field) = def.fields.get("Field") else {
                        continue;
                    };
                    let target = get(def, "Select").unwrap_or("");
                    let retired = if target == "Self" {
                        hosts(section)
                            .iter()
                            .any(|host| super::super::schema::retired_name(host, &field.value))
                    } else {
                        target.starts_with("Tag:")
                            && super::super::schema::retired_name("Entity", &field.value)
                    };
                    if retired {
                        fail(
                            errors,
                            &field.location,
                            format!("retired binding field {}", field.value),
                        );
                    }
                }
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
                if let Some(host) = get(section, "Kind") {
                    for (key, field) in &section.fields {
                        if super::super::schema::retired_name(host, key) {
                            fail(
                                errors,
                                &field.location,
                                format!("retired template field {key}"),
                            );
                        }
                    }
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
                for host in hosts(section) {
                    if !hosts(def).contains(&host) || !groups.insert((host.clone(), preset)) {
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
                            || super::super::schema::retired_name(&host, name)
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
