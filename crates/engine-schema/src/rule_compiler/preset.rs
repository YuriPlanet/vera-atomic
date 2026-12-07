// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::parse::{Fixed, Index, Parse};
use super::{Diagnostic, Field, Section, SourceLocation};
use std::collections::{BTreeMap, BTreeSet};

type Sections = BTreeMap<(String, String), Section>;
type ParsedArguments<'a> = Vec<(&'a str, Option<&'a str>)>;
const META: &[&str] = &["Preset", "PresetSection", "PresetBinding", "PresetCompat"];

fn fail(errors: &mut Vec<Diagnostic>, loc: &SourceLocation, message: impl Into<String>) {
    errors.push(Diagnostic {
        source: loc.source.clone(),
        section: loc.section.clone(),
        line: loc.line,
        message: message.into(),
    });
}
fn get<'a>(section: &'a Section, key: &str) -> Option<&'a str> {
    section.fields.get(key).map(|f| f.value.as_str())
}
fn metadata_list<'a>(
    section: &'a Section,
    key: &str,
    errors: &mut Vec<Diagnostic>,
    location: &SourceLocation,
) -> Option<Vec<&'a str>> {
    match super::parse::list(get(section, key).unwrap_or("")) {
        Ok(items) => Some(items),
        Err(message) => {
            let location = section.fields.get(key).map_or(location, |f| &f.location);
            fail(errors, location, format!("invalid {key}: {message}"));
            None
        }
    }
}
fn render(template: &str, vars: &BTreeMap<String, String>) -> Result<String, String> {
    let mut rest = template;
    let mut out = String::new();
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        rest = &rest[start + 2..];
        let end = rest.find('}').ok_or("unclosed template variable")?;
        let key = &rest[..end];
        out.push_str(
            vars.get(key)
                .ok_or_else(|| format!("unknown template variable {key}"))?,
        );
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}
fn parse_call(value: &str) -> Option<(&str, ParsedArguments<'_>)> {
    if !value.contains('(') {
        return None;
    }
    let (name, items) = super::parse::call(value).ok()?;
    let mut args = Vec::new();
    for item in items {
        if let Some((key, value)) = item.split_once('=') {
            if key.trim().is_empty() || value.trim().is_empty() {
                return None;
            }
            args.push((value.trim(), Some(key.trim())));
        } else {
            args.push((item, None));
        }
    }
    Some((name.trim(), args))
}
fn append(
    sections: &mut Sections,
    entity: &str,
    key: &str,
    value: &str,
    location: &SourceLocation,
) {
    let section = sections
        .get_mut(&(String::from("Entity"), entity.to_owned()))
        .expect("selected entity exists");
    if matches!(key, "AutoNameTag" | "Vision.Radius") {
        let incoming = Field {
            value: value.into(),
            location: location.clone(),
            is_default: false,
        };
        set_default_scalar(section, key, incoming);
        return;
    }
    let field = section.fields.entry(key.into()).or_insert_with(|| Field {
        value: String::new(),
        location: location.clone(),
        is_default: false,
    });
    if !field.value.split(',').any(|s| s.trim() == value) {
        if !field.value.trim().is_empty() {
            field.value.push(',');
        }
        field.value.push_str(value);
    }
}

fn set_auto_name_tag(section: &mut Section, value: Field) {
    set_default_scalar(section, "AutoNameTag", value);
}
fn set_default_scalar(section: &mut Section, key: &str, value: Field) {
    let field = section
        .fields
        .entry(key.into())
        .or_insert_with(|| value.clone());
    if field.is_default {
        *field = value;
    }
}
fn apply(
    sections: &mut Sections,
    defs: &Sections,
    errors: &mut Vec<Diagnostic>,
    host: &str,
    preset: &str,
    supplied: Vec<(String, Option<String>, SourceLocation)>,
    loc: &SourceLocation,
) {
    let Some(def) = defs.get(&("Preset".into(), preset.into())) else {
        fail(errors, loc, format!("unknown preset {preset}"));
        return;
    };
    let Some(arguments) = metadata_list(def, "Arguments", errors, loc) else {
        return;
    };
    let Some(positionals) = metadata_list(def, "Positional", errors, loc) else {
        return;
    };
    let Some(required) = metadata_list(def, "Required", errors, loc) else {
        return;
    };
    let Some(templates) = metadata_list(def, "Templates", errors, loc) else {
        return;
    };
    let Some(bindings) = metadata_list(def, "Bindings", errors, loc) else {
        return;
    };
    let allowed: BTreeSet<_> = arguments.iter().copied().collect();
    if allowed.len() != arguments.len()
        || allowed.contains("Entity")
        || positionals.iter().any(|x| !allowed.contains(x))
    {
        fail(
            errors,
            loc,
            format!("invalid declaration for preset {preset}"),
        );
        return;
    }
    let mut vars = BTreeMap::new();
    let mut var_locations = BTreeMap::new();
    vars.insert("Entity".into(), host.into());
    let mut next_pos = 0;
    let mut named = false;
    for (value, key, argument_location) in supplied {
        let key = if let Some(key) = key {
            named = true;
            key
        } else {
            if named || next_pos >= positionals.len() {
                fail(
                    errors,
                    &argument_location,
                    format!("invalid positional argument for preset {preset}"),
                );
                return;
            }
            let key = positionals[next_pos].to_owned();
            next_pos += 1;
            key
        };
        if !allowed.contains(key.as_str()) || vars.insert(key.clone(), value).is_some() {
            fail(
                errors,
                &argument_location,
                format!("unknown or duplicate argument {key} for preset {preset}"),
            );
            return;
        }
        var_locations.insert(key, argument_location);
    }
    for arg in &arguments {
        if !vars.contains_key(*arg)
            && let Some(default) = get(def, &format!("Default.{arg}"))
        {
            match render(default, &vars) {
                Ok(value) => {
                    vars.insert((*arg).into(), value);
                }
                Err(message) => {
                    fail(errors, loc, message);
                    return;
                }
            }
        }
    }
    for required in required {
        if !allowed.contains(required) || !vars.contains_key(required) {
            fail(
                errors,
                loc,
                format!("missing or undeclared argument {required} for preset {preset}"),
            );
            return;
        }
    }
    for arg in &arguments {
        if get(def, &format!("Type.{arg}")) == Some("List")
            && let Some(value) = vars.get_mut(*arg)
            && value.starts_with('(')
            && value.ends_with(')')
        {
            *value = value[1..value.len() - 1].to_owned();
        }
        let Some(value) = vars.get(*arg) else {
            continue;
        };
        let arg_location = var_locations.get(*arg).unwrap_or(loc);
        match get(def, &format!("Type.{arg}")).unwrap_or("Name") {
            "Name" if !crate::named(value) => {
                fail(
                    errors,
                    arg_location,
                    format!("invalid argument {arg} for preset {preset}"),
                );
                return;
            }
            "Name" => (),
            "Int" => {
                let min = get(def, &format!("Min.{arg}")).map(str::parse::<i64>);
                let max = get(def, &format!("Max.{arg}")).map(str::parse::<i64>);
                let n = value.parse::<i64>();
                if n.is_err()
                    || min.as_ref().is_some_and(Result::is_err)
                    || max.as_ref().is_some_and(Result::is_err)
                    || min
                        .and_then(Result::ok)
                        .is_some_and(|m| n.as_ref().unwrap() < &m)
                    || max
                        .and_then(Result::ok)
                        .is_some_and(|m| n.as_ref().unwrap() > &m)
                {
                    fail(
                        errors,
                        arg_location,
                        format!("invalid integer argument {arg} for preset {preset}"),
                    );
                    return;
                }
            }
            "Fixed" => {
                let mut index = Index::default();
                let parsed = Fixed::parse(value, &mut index).map(|v| v.0);
                let min = get(def, &format!("Min.{arg}"))
                    .map(|s| Fixed::parse(s, &mut index).map(|v| v.0));
                let max = get(def, &format!("Max.{arg}"))
                    .map(|s| Fixed::parse(s, &mut index).map(|v| v.0));
                if parsed.is_err()
                    || min.as_ref().is_some_and(Result::is_err)
                    || max.as_ref().is_some_and(Result::is_err)
                    || min
                        .and_then(Result::ok)
                        .is_some_and(|v| parsed.as_ref().is_ok_and(|n| *n < v))
                    || max
                        .and_then(Result::ok)
                        .is_some_and(|v| parsed.as_ref().is_ok_and(|n| *n > v))
                {
                    fail(
                        errors,
                        arg_location,
                        format!("invalid fixed argument {arg} for preset {preset}"),
                    );
                    return;
                }
            }
            "Bool" => {
                if bool::parse(value, &mut Index::default()).is_err() {
                    fail(
                        errors,
                        arg_location,
                        format!("invalid boolean argument {arg} for preset {preset}"),
                    );
                    return;
                }
            }
            "List" => {
                if super::parse::list(value).is_err() {
                    fail(
                        errors,
                        arg_location,
                        format!("invalid list argument {arg} for preset {preset}"),
                    );
                    return;
                }
            }
            _ => {
                fail(errors, loc, format!("unknown argument type for {arg}"));
                return;
            }
        }
    }
    for template in templates {
        let Some(section) = defs.get(&("PresetSection".into(), template.into())) else {
            fail(errors, loc, format!("unknown preset section {template}"));
            return;
        };
        let result = (|| -> Result<(String, String, BTreeMap<String, Field>, bool), String> {
            let kind = render(get(section, "Kind").ok_or("missing template Kind")?, &vars)?;
            let name = render(get(section, "Name").ok_or("missing template Name")?, &vars)?;
            if super::schema::kind(&kind).is_none() || !crate::named(&name) {
                return Err(format!("invalid generated section {kind}:{name}"));
            }
            let ensure = match get(section, "Ensure").unwrap_or("no") {
                "yes" => true,
                "no" => false,
                _ => return Err("invalid Ensure value".into()),
            };
            let mut fields = BTreeMap::new();
            for (key, field) in &section.fields {
                if ["Kind", "Name", "Ensure"].contains(&key.as_str()) {
                    continue;
                }
                fields.insert(
                    key.clone(),
                    Field {
                        value: render(&field.value, &vars)?,
                        location: var_locations
                            .iter()
                            .find(|(name, _)| field.value.contains(&format!("${{{name}}}")))
                            .map_or_else(|| loc.clone(), |(_, location)| location.clone()),
                        is_default: false,
                    },
                );
            }
            Ok((kind, name, fields, ensure))
        })();
        match result {
            Err(message) => {
                fail(errors, loc, message);
                return;
            }
            Ok((kind, name, fields, ensure)) => {
                let key = (kind.clone(), name.clone());
                if let Some(existing) = sections.get_mut(&key) {
                    if !ensure
                        || fields.iter().any(|(k, v)| {
                            !(kind == "Entity" && k == "AutoNameTag")
                                && existing.fields.get(k).map(|f| &f.value) != Some(&v.value)
                        })
                    {
                        fail(
                            errors,
                            loc,
                            format!(
                                "generated section {kind}:{name} already exists with incompatible fields"
                            ),
                        );
                        return;
                    }
                    if kind == "Entity"
                        && let Some(auto_name_tag) = fields.get("AutoNameTag")
                    {
                        set_auto_name_tag(existing, auto_name_tag.clone());
                    }
                } else {
                    sections.insert(
                        key,
                        Section {
                            kind,
                            name,
                            fields,
                            location: loc.clone(),
                        },
                    );
                }
            }
        }
    }
    for binding in bindings {
        let Some(definition) = defs.get(&("PresetBinding".into(), binding.into())) else {
            fail(errors, loc, format!("unknown preset binding {binding}"));
            return;
        };
        let result = (|| -> Result<(String, String, String), String> {
            Ok((
                render(
                    get(definition, "Select").ok_or("missing binding Select")?,
                    &vars,
                )?,
                render(
                    get(definition, "Field").ok_or("missing binding Field")?,
                    &vars,
                )?,
                render(
                    get(definition, "Value").ok_or("missing binding Value")?,
                    &vars,
                )?,
            ))
        })();
        let (select, field, value) = match result {
            Ok(v) => v,
            Err(e) => {
                fail(errors, loc, e);
                return;
            }
        };
        let targets: Vec<String> = if select == "Self" {
            vec![host.into()]
        } else if let Some(tag) = select.strip_prefix("Tag:") {
            sections
                .values()
                .filter(|s| {
                    s.kind == "Entity"
                        && (s.name == tag
                            || get(s, "Tags").is_some_and(|v| {
                                super::parse::list(v).is_ok_and(|tags| tags.contains(&tag))
                            }))
                })
                .map(|s| s.name.clone())
                .collect()
        } else {
            fail(errors, loc, format!("invalid binding selector {select}"));
            return;
        };
        if targets.is_empty() {
            fail(
                errors,
                loc,
                format!("binding {binding} selects no entities"),
            );
            return;
        }
        for target in targets {
            append(sections, &target, &field, &value, loc);
        }
    }
}

pub(super) fn expand(sections: &mut Sections, errors: &mut Vec<Diagnostic>) {
    let mut defs = Sections::new();
    let meta: Vec<_> = sections
        .keys()
        .filter(|(kind, _)| META.contains(&kind.as_str()))
        .cloned()
        .collect();
    for key in meta {
        defs.insert(key.clone(), sections.remove(&key).unwrap());
    }
    let hosts: Vec<_> = sections
        .values()
        .filter(|s| s.kind == "Entity")
        .map(|s| s.name.clone())
        .collect();
    for host in hosts {
        let key = ("Entity".into(), host.clone());
        let explicit = sections.get_mut(&key).unwrap().fields.remove("@Preset");
        let mut calls = explicit.as_ref().map(|field| {
            let parsed = super::parse::list(&field.value).and_then(|items| {
                if items.is_empty() {
                    return Err("empty preset list".to_owned());
                }
                items
                    .into_iter()
                    .map(|item| {
                        parse_call(item).ok_or_else(|| "invalid preset invocation".to_owned())
                    })
                    .collect::<Result<Vec<_>, _>>()
            });
            match parsed {
                Ok(calls) => calls,
                Err(message) => {
                    fail(errors, &field.location, message);
                    Vec::new()
                }
            }
        });
        for compat in defs.values().filter(|s| s.kind == "PresetCompat") {
            let Some(preset) = get(compat, "Preset") else {
                fail(
                    errors,
                    &compat.location,
                    "compatibility mapping missing Preset",
                );
                continue;
            };
            let maps: Vec<_> = compat
                .fields
                .iter()
                .filter_map(|(k, v)| k.strip_prefix("Map.").map(|arg| (arg, v.value.as_str())))
                .collect();
            let mut args = Vec::new();
            let mut loc = None;
            let mut authored = false;
            for (arg, field) in maps {
                if field == "AutoNameTag" {
                    if let Some(value) = sections.get(&key).unwrap().fields.get(field) {
                        fail(
                            errors,
                            &value.location,
                            "AutoNameTag is reserved and cannot be used as a PresetCompat mapping",
                        );
                    }
                    continue;
                }
                if let Some(value) = sections.get_mut(&key).unwrap().fields.remove(field) {
                    if loc.is_none() || (!value.is_default && !authored) {
                        loc = Some(value.location.clone());
                    }
                    authored |= !value.is_default;
                    args.push((value.value, Some(arg.to_owned()), value.location));
                }
            }
            if let Some(loc) = loc {
                let matching_call = calls
                    .as_ref()
                    .is_some_and(|calls| calls.iter().any(|(name, _)| *name == preset));
                let explicit_default = explicit.as_ref().is_some_and(|field| field.is_default);
                if matching_call && !explicit_default && !authored {
                    // An authored invocation wins over imported compatibility defaults.
                    continue;
                }
                if matching_call && explicit_default && authored {
                    // Authored compatibility fields win over an imported invocation.
                    if let Some(calls) = calls.as_mut() {
                        calls.retain(|(name, _)| *name != preset);
                    }
                } else if matching_call {
                    fail(
                        errors,
                        &loc,
                        format!("cannot combine preset {preset} with compatibility fields"),
                    );
                    continue;
                }
                apply(sections, &defs, errors, &host, preset, args, &loc);
            }
        }
        if let (Some(field), Some(calls)) = (explicit.as_ref(), calls) {
            for (name, args) in calls {
                apply(
                    sections,
                    &defs,
                    errors,
                    &host,
                    name,
                    args.into_iter()
                        .map(|(v, k)| (v.into(), k.map(str::to_owned), field.location.clone()))
                        .collect(),
                    &field.location,
                );
            }
        }
    }
}
