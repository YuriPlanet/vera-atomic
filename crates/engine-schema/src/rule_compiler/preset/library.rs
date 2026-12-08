// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Validate metadata independent of any particular host or parameter values.
pub(crate) fn validate_library(sections: &Sections, errors: &mut Vec<Diagnostic>) {
    for section in sections.values() {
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
                    && !["Legacy", "Default", "Append", "Prepend"].contains(&field.value.as_str())
                {
                    fail(errors, &field.location, "invalid binding mode");
                }
            }
            "PresetCompat" => {
                if !section.fields.contains_key("Preset") {
                    fail(
                        errors,
                        &section.location,
                        "compatibility mapping missing Preset",
                    );
                }
                if let Some(preset) = get(section, "Preset")
                    && let Some(def) = sections.get(&("Preset".into(), preset.into()))
                    && let Some(arguments) = metadata_list(def, "Arguments", errors, &def.location)
                {
                    for (key, field) in &section.fields {
                        if let Some(argument) = key.strip_prefix("Map.")
                            && (!arguments.contains(&argument)
                                || field.value.is_empty()
                                || field.value == "AutoNameTag")
                        {
                            fail(
                                errors,
                                &field.location,
                                "invalid compatibility argument mapping",
                            );
                        }
                    }
                }
            }
            _ => {}
        }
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
    }
}
