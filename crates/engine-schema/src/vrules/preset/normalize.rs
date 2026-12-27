// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Part, PresetPack, Record};
use crate::{Diagnostic, IniLayer, rule_compiler::load_sections};
use std::collections::{BTreeMap, BTreeSet};

use crate::rule_compiler::singleton;

fn variable_suffix(name: &str) -> Option<Vec<String>> {
    let mut rest = name;
    let mut vars = Vec::new();
    let mut literal = false;
    while let Some(pos) = rest.find("${") {
        literal |= pos != 0;
        rest = &rest[pos + 2..];
        let end = rest.find('}')?;
        vars.push(rest[..end].to_owned());
        rest = &rest[end + 1..];
    }
    literal |= !rest.is_empty();
    (literal || vars.len() != 1).then_some(vars)
}

fn may_overlap(a: &str, b: &str) -> bool {
    if a == b {
        return false;
    }
    fn edges(name: &str) -> (&str, &str, bool) {
        let Some(first) = name.find("${") else {
            return (name, name, false);
        };
        let Some(last) = name.rfind('}') else {
            return ("", "", true);
        };
        (&name[..first], &name[last + 1..], true)
    }
    let (ap, asuffix, av) = edges(a);
    let (bp, bsuffix, bv) = edges(b);
    if !av && !bv {
        return false;
    }
    if !av {
        return a.starts_with(bp) && a.ends_with(bsuffix);
    }
    if !bv {
        return b.starts_with(ap) && b.ends_with(asuffix);
    }
    (ap.starts_with(bp) || bp.starts_with(ap))
        && (asuffix.ends_with(bsuffix) || bsuffix.ends_with(asuffix))
}

fn identifier(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '$' | '{' | '}')
}

fn reference_field(key: &str) -> bool {
    matches!(
        key,
        "Tags"
            | "RequireTags"
            | "ForbidTags"
            | "IndexTag"
            | "Counters"
            | "Events"
            | "Watch.Filter"
            | "Watch.Enabled"
            | "All"
            | "Any"
            | "Not"
            | "Sequence"
            | "Set"
            | "Abilities"
            | "Statuses"
            | "UiBindings"
            | "CastSteps"
            | "TargetFilter"
            | "SearchArea"
            | "AutoSearchArea"
            | "Sustain.Area"
            | "Sustain.Key"
            | "CaptureArea"
            | "QueueManager"
            | "Locomotor"
            | "Armor"
            | "Warhead"
            | "Pulse"
    )
}

fn literal_field(kind: &str, key: &str) -> bool {
    matches!(
        (kind, key),
        ("Locomotor", "InitialAim") | ("Filter", "AllowRelation")
    ) || matches!(
        key,
        "Scope"
            | "Mode"
            | "TriggerMode"
            | "CostMode"
            | "Shape"
            | "Layer"
            | "Ensure"
            | "Watch.Scope"
            | "Watch.Edge"
            | "Watch.Initial"
            | "Watch.Quota"
            | "Watch.Disable"
            | "Watch.Until"
    )
}

fn default_usage(
    sections: &BTreeMap<(String, String), crate::rule_compiler::Section>,
    preset: &crate::rule_compiler::Section,
    argument: &str,
) -> Option<bool> {
    let variable = format!("${{{argument}}}");
    let mut usage = None;
    for (list_key, kind) in [
        ("Templates", "PresetSection"),
        ("Bindings", "PresetBinding"),
    ] {
        let Some(list) = preset.fields.get(list_key) else {
            continue;
        };
        for name in list.value.split(',').map(str::trim) {
            let Some(definition) = sections.get(&(kind.into(), name.into())) else {
                continue;
            };
            let actual_kind = definition
                .fields
                .get("Kind")
                .map_or("", |field| field.value.as_str());
            let binding_field = definition
                .fields
                .get("Field")
                .map_or("", |field| field.value.as_str());
            for (key, field) in &definition.fields {
                if !field.value.contains(&variable) {
                    continue;
                }
                let reference =
                    if kind == "PresetBinding" && key == "Value" && reference_field(binding_field)
                        || reference_field(key)
                    {
                        Some(true)
                    } else if key == "Name"
                        || literal_field(actual_kind, key)
                        || kind == "PresetBinding"
                            && key == "Value"
                            && (binding_field == "InitialAim"
                                || literal_field(actual_kind, binding_field))
                    {
                        Some(false)
                    } else {
                        None
                    };
                let reference = reference?;
                if usage.is_some_and(|previous| previous != reference) {
                    return None;
                }
                usage = Some(reference);
            }
        }
    }
    usage
}

pub(super) fn tokenize(
    value: &str,
    names: &[(String, u32, Vec<String>)],
    automatic: bool,
) -> Result<Vec<Part>, &'static str> {
    let mut parts = Vec::new();
    let mut plain = String::new();
    let mut offset = 0;
    while offset < value.len() {
        let remaining = &value[offset..];
        if let Some(marker) = remaining.strip_prefix("@Private(") {
            let end = marker.find(')').ok_or("unclosed @Private reference")?;
            let name = &marker[..end];
            let (_, id, vars) = names
                .iter()
                .find(|entry| entry.0 == name)
                .ok_or("unknown @Private reference")?;
            if !plain.is_empty() {
                parts.push(Part::Text(std::mem::take(&mut plain)));
            }
            parts.push(Part::Private(*id));
            for var in vars {
                parts.push(Part::Text(format!("_${{{var}}}")));
            }
            offset += "@Private(".len() + end + 1;
            continue;
        }
        let previous = value[..offset].chars().next_back();
        let found = names.iter().find(|(name, _, _)| {
            remaining.starts_with(name)
                && previous.is_none_or(|c| !identifier(c))
                && !remaining[name.len()..].starts_with('(')
                && remaining[name.len()..]
                    .chars()
                    .next()
                    .is_none_or(|c| !identifier(c))
        });
        if let Some((name, id, vars)) = found {
            if !automatic {
                return Err("ambiguous private reference; use @Private(name)");
            }
            if !plain.is_empty() {
                parts.push(Part::Text(std::mem::take(&mut plain)));
            }
            parts.push(Part::Private(*id));
            for var in vars {
                parts.push(Part::Text(format!("_${{{var}}}")));
            }
            offset += name.len();
        } else {
            let c = remaining.chars().next().expect("nonempty suffix");
            plain.push(c);
            offset += c.len_utf8();
        }
    }
    if !plain.is_empty() {
        parts.push(Part::Text(plain));
    }
    Ok(parts)
}

pub(super) fn compile(layers: &[IniLayer<'_>]) -> Result<PresetPack, Vec<Diagnostic>> {
    let (sections, mut errors) = load_sections(layers);
    crate::rule_compiler::preset::validate_library(&sections, &mut errors);
    for section in sections.values() {
        if let Some(field) = section.fields.get("@PublicBinding") {
            errors.push(Diagnostic {
                source: field.location.source.clone(),
                section: field.location.section.clone(),
                line: field.location.line,
                message: "preset libraries use PublicName for explicitly shared Tag or UiSlot"
                    .into(),
            });
        }
    }
    let templates: Vec<_> = sections
        .values()
        .filter(|section| section.kind == "PresetSection")
        .filter_map(|section| section.fields.get("Kind").zip(section.fields.get("Name")))
        // A name supplied entirely by the caller survives anonymization.
        // Classify once, outside the pairwise collision scan.
        .map(|(kind, name)| (kind, name, variable_suffix(&name.value).is_some()))
        .collect();
    if templates.len() > 4096 {
        errors.push(Diagnostic {
            source: "<preset library>".into(),
            section: String::new(),
            line: 0,
            message: "too many preset templates to check name collisions".into(),
        });
    } else {
        for (index, &(kind, name, rewritten)) in templates.iter().enumerate() {
            for &(other_kind, other, other_rewritten) in &templates[..index] {
                // If neither name changes, normal expansion checks the actual
                // argument values (including Ensure) in both formats.
                if kind.value == other_kind.value
                    && (rewritten || other_rewritten)
                    && may_overlap(&name.value, &other.value)
                {
                    errors.push(Diagnostic { source: name.location.source.clone(), section: name.location.section.clone(), line: name.location.line,
                        message: "generated names may collide before anonymization; choose disjoint name patterns".into() });
                    break;
                }
            }
        }
    }
    for section in sections.values().filter(|section| section.kind == "Preset") {
        for (field_name, kind) in [
            ("Templates", "PresetSection"),
            ("Bindings", "PresetBinding"),
        ] {
            let Some(field) = section.fields.get(field_name) else {
                continue;
            };
            if field.value.trim().is_empty() {
                continue;
            }
            for name in field.value.split(',').map(str::trim) {
                if name.is_empty() || !sections.contains_key(&(kind.to_owned(), name.to_owned())) {
                    errors.push(Diagnostic {
                        source: field.location.source.clone(),
                        section: field.location.section.clone(),
                        line: field.location.line,
                        message: format!("{field_name} references an unknown library definition"),
                    });
                }
            }
        }
    }
    let mut private = BTreeSet::new();
    let mut public_names = BTreeSet::new();
    for section in sections
        .values()
        .filter(|section| section.kind == "PresetSection")
    {
        let Some(public) = section.fields.get("PublicName") else {
            continue;
        };
        if public.value != "yes"
            || section
                .fields
                .get("Ensure")
                .map(|field| field.value.as_str())
                != Some("yes")
            || !section
                .fields
                .get("Kind")
                .is_some_and(|field| matches!(field.value.as_str(), "Tag" | "UiSlot"))
            || !section.fields.contains_key("Name")
        {
            errors.push(Diagnostic {
                source: public.location.source.clone(),
                section: public.location.section.clone(),
                line: public.location.line,
                message: "PublicName=yes requires Ensure=yes and Kind=Tag or UiSlot".into(),
            });
        } else if let Some(name) = section.fields.get("Name") {
            public_names.insert(name.value.clone());
        }
    }
    for section in sections.values() {
        if section.kind != "Preset" && !singleton(&section.kind) {
            private.insert(section.name.clone());
        }
        if section.kind == "PresetSection"
            && let Some(name) = section.fields.get("Name")
            && variable_suffix(&name.value).is_some()
            && !public_names.contains(&name.value)
        {
            let vars = variable_suffix(&name.value).unwrap_or_default();
            let free: BTreeSet<_> = vars
                .iter()
                .filter(|name| name.as_str() != "SectionKind")
                .collect();
            if free.len() > 1 {
                errors.push(Diagnostic {
                    source: name.location.source.clone(), section: name.location.section.clone(),
                    line: name.location.line,
                    message: "private generated name has multiple variable boundaries that cannot be anonymized without changing collisions".into(),
                });
            }
            private.insert(name.value.clone());
        }
    }
    for section in sections.values() {
        if section.kind == "Preset"
            && sections.values().any(|other| {
                other.name == section.name
                    && !matches!(other.kind.as_str(), "Preset" | "PresetCompat")
            })
        {
            errors.push(Diagnostic {
                source: section.location.source.clone(),
                section: section.location.section.clone(),
                line: section.location.line,
                message: "public preset name conflicts with a private library name".into(),
            });
        }
        if private.contains(&section.name) && public_names.contains(&section.name) {
            errors.push(Diagnostic {
                source: section.location.source.clone(),
                section: section.location.section.clone(),
                line: section.location.line,
                message: "a public generated name conflicts with a private library name".into(),
            });
        }
    }
    for section in sections.values() {
        if section.kind == "Preset" && section.name.starts_with("__Vrp") {
            errors.push(Diagnostic {
                source: section.location.source.clone(),
                section: section.location.section.clone(),
                line: section.location.line,
                message: "preset name uses the reserved preset-pack namespace".into(),
            });
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut names: Vec<_> = private
        .into_iter()
        .enumerate()
        .map(|(id, name)| {
            let vars = variable_suffix(&name).unwrap_or_default();
            (name, id as u32, vars)
        })
        .collect();
    names.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(&b.0)));
    let mut defaults = BTreeMap::new();
    for section in sections.values().filter(|section| section.kind == "Preset") {
        for (key, field) in &section.fields {
            let Some(argument) = key.strip_prefix("Default.") else {
                continue;
            };
            if names.iter().any(|entry| entry.0 == field.value) {
                defaults.insert(
                    (section.name.clone(), key.clone()),
                    default_usage(&sections, section, argument),
                );
            }
        }
    }
    let records = sections
        .into_values()
        .map(|section| {
            let public_name = section.kind == "PresetSection"
                && section
                    .fields
                    .get("PublicName")
                    .is_some_and(|field| field.value == "yes");
            let name = if section.kind == "Preset" || singleton(&section.kind) {
                vec![Part::Text(section.name.clone())]
            } else {
                tokenize(&section.name, &names, true).expect("declared private name")
            };
            let effective_kind = section
                .fields
                .get("Kind")
                .map(|field| field.value.clone())
                .unwrap_or_else(|| section.kind.clone());
            let binding_field = section
                .fields
                .get("Field")
                .map(|field| field.value.clone())
                .unwrap_or_default();
            let fields = section
                .fields
                .into_iter()
                .filter(|(key, _)| !(section.kind == "PresetSection" && key == "PublicName"))
                .map(|(key, field)| {
                    let key_parts = if section.kind == "Preset" || section.kind == "PresetCompat" {
                        vec![Part::Text(key.clone())]
                    } else {
                        match tokenize(&key, &names, false) {
                            Ok(parts) => parts,
                            Err(message) => {
                                errors.push(Diagnostic {
                                    source: field.location.source.clone(),
                                    section: field.location.section.clone(),
                                    line: field.location.line,
                                    message: message.into(),
                                });
                                Vec::new()
                            }
                        }
                    };
                    let field_key = if section.kind == "PresetBinding" && key == "Value" {
                        binding_field.as_str()
                    } else {
                        key.as_str()
                    };
                    let public_value = matches!(
                        key.as_str(),
                        "Kind"
                            | "HostKinds"
                            | "Arguments"
                            | "Positional"
                            | "Required"
                            | "Field"
                            | "Mode"
                    ) || section.kind == "PresetCompat"
                        && (key == "Preset" || key.starts_with("Map."))
                        || key.starts_with("Type.")
                        || key.starts_with("Min.")
                        || key.starts_with("Max.")
                        || key == "Select" && field.value == "Self"
                        || literal_field(&effective_kind, field_key);
                    let default_usage = defaults.get(&(section.name.clone(), key.clone()));
                    let value = if public_value || default_usage == Some(&Some(false)) {
                        vec![Part::Text(field.value)]
                    } else {
                        let automatic = section.kind == "Preset"
                            && matches!(key.as_str(), "Templates" | "Bindings")
                            || section.kind == "PresetSection" && key == "Name"
                            || reference_field(field_key)
                            || default_usage == Some(&Some(true));
                        let parsed = if !automatic
                            && matches!(
                                field_key,
                                "Event"
                                    | "Effect"
                                    | "Effects"
                                    | "Condition"
                                    | "Op"
                                    | "Expr"
                                    | "Source"
                            ) {
                            super::expression::expression(field_key, &field.value, &names)
                        } else {
                            tokenize(&field.value, &names, automatic)
                        };
                        match parsed {
                            Ok(parts) => parts,
                            Err(message) => {
                                errors.push(Diagnostic {
                                    source: field.location.source.clone(),
                                    section: field.location.section.clone(),
                                    line: field.location.line,
                                    message: message.into(),
                                });
                                Vec::new()
                            }
                        }
                    };
                    (key_parts, value)
                })
                .collect();
            Record {
                kind: section.kind,
                name,
                public_name,
                fields,
            }
        })
        .collect();
    if errors.is_empty() {
        Ok(PresetPack { records })
    } else {
        Err(errors)
    }
}
