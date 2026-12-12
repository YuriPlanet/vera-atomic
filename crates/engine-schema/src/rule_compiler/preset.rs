// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::parse::{Fixed, Index, Parse};
use super::{Diagnostic, Field, Section, SourceLocation};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) mod calc;
mod library;
pub(crate) use library::validate_library;

type Sections = BTreeMap<(String, String), Section>;
type ParsedArguments<'a> = Vec<(&'a str, Option<&'a str>)>;
const META: &[&str] = &["Preset", "PresetSection", "PresetBinding", "PresetCompat"];
const HOST_KINDS: &[&str] = &["Entity", "Ability", "Effect", "Locomotor"];

struct Definitions {
    sections: Sections,
    host_kinds: BTreeMap<(String, String), Vec<String>>,
    private_templates: BTreeMap<String, bool>,
}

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
#[derive(Default)]
struct Defaults(BTreeMap<(String, String, String), (String, SourceLocation)>);
impl Defaults {
    fn bind(
        &mut self,
        section: &mut Section,
        key: &str,
        (value, number): (&str, Option<calc::Number>),
        mode: &str,
        location: &SourceLocation,
        errors: &mut Vec<Diagnostic>,
    ) {
        let id = (section.kind.clone(), section.name.clone(), key.to_owned());
        if mode == "Default" {
            if let Some((first, origin)) = self.0.get(&id) {
                if first != value {
                    fail(
                        errors,
                        location,
                        format!(
                            "conflicting defaults for {key}: {first} from {}:{} [{}] and {value} from [{}]",
                            origin.source, origin.line, origin.section, location.section
                        ),
                    );
                }
            } else if !section.fields.contains_key(key) {
                self.0.insert(id, (value.into(), location.clone()));
                set_default_scalar(
                    section,
                    key,
                    Field {
                        number,
                        value: value.into(),
                        location: location.clone(),
                    },
                );
            }
            return;
        }
        let old = get(section, key).unwrap_or("");
        let (Ok(before), Ok(after)) = (super::parse::list(old), super::parse::list(value)) else {
            fail(errors, location, "invalid list binding");
            return;
        };
        let mut result = Vec::new();
        let (a, b) = if mode == "Prepend" {
            (after, before)
        } else {
            (before, after)
        };
        for item in a.into_iter().chain(b) {
            if (section.kind == "Entity" && key == "Abilities") || !result.contains(&item) {
                result.push(item);
            }
        }
        section.fields.insert(
            key.into(),
            Field {
                number: None,
                value: result.join(","),
                location: location.clone(),
            },
        );
    }
}

fn set_default_scalar(section: &mut Section, key: &str, value: Field) {
    section.fields.entry(key.into()).or_insert(value);
}
fn apply(
    defaults: &mut Defaults,
    sections: &mut Sections,
    defs: &Definitions,
    errors: &mut Vec<Diagnostic>,
    host: &(String, String),
    (preset, loc): (&str, &SourceLocation),
    supplied: Vec<(String, Option<String>, SourceLocation)>,
) {
    let def_key = ("Preset".into(), preset.into());
    let Some(def) = defs.sections.get(&def_key) else {
        fail(errors, loc, format!("unknown preset {preset}"));
        return;
    };
    let Some(host_kinds) = defs.host_kinds.get(&def_key) else {
        return;
    };
    if !host_kinds.contains(&host.0) {
        fail(
            errors,
            loc,
            format!("preset {preset} cannot be applied to {}", host.0),
        );
        return;
    }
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
        || ["Entity", "Section", "SectionKind"]
            .iter()
            .any(|key| allowed.contains(key))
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
    vars.insert("Section".into(), host.1.clone());
    vars.insert("SectionKind".into(), host.0.clone());
    if host.0 == "Entity" {
        vars.insert("Entity".into(), host.1.clone());
    }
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
        let Some(section) = defs
            .sections
            .get(&("PresetSection".into(), template.into()))
        else {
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
                        number: None,
                        value: render(&field.value, &vars)?,
                        location: var_locations
                            .iter()
                            .find(|(name, _)| field.value.contains(&format!("${{{name}}}")))
                            .map_or_else(|| loc.clone(), |(_, location)| location.clone()),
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
                        set_default_scalar(existing, "AutoNameTag", auto_name_tag.clone());
                    }
                    if ensure
                        && matches!(kind.as_str(), "Tag" | "UiSlot")
                        && defs
                            .private_templates
                            .get(template)
                            .copied()
                            .unwrap_or(true)
                    {
                        existing.externally_bindable.get_or_insert(true);
                    }
                } else {
                    sections.insert(
                        key,
                        Section {
                            externally_bindable: (ensure
                                && matches!(kind.as_str(), "Tag" | "UiSlot")
                                && defs
                                    .private_templates
                                    .get(template)
                                    .copied()
                                    .unwrap_or(true))
                            .then_some(true),
                            private_to_preset_pack: defs
                                .private_templates
                                .get(template)
                                .is_some_and(|public| !public),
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
        let Some(definition) = defs.sections.get(&("PresetBinding".into(), binding.into())) else {
            fail(errors, loc, format!("unknown preset binding {binding}"));
            return;
        };
        let number = match calc::binding(
            get(definition, "Value").unwrap_or_default(),
            def,
            Some(&vars),
        ) {
            Ok(v) => v,
            Err(message) => {
                fail(errors, &definition.location, message);
                return;
            }
        };
        let result = (|| -> Result<(String, String, String, &str), String> {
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
                get(definition, "Mode").unwrap_or("Default"),
            ))
        })();
        let (select, field, value, mode) = match result {
            Ok(v) => v,
            Err(e) => {
                fail(errors, loc, e);
                return;
            }
        };
        if !["Default", "Append", "Prepend"].contains(&mode) {
            fail(errors, loc, format!("invalid binding mode {mode}"));
            return;
        }
        if number.is_some() && mode != "Default" {
            fail(errors, loc, "Calc needs a numeric default binding");
            return;
        }
        let targets: Vec<(String, String)> = if select == "Self" {
            vec![host.clone()]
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
                .map(|s| (s.kind.clone(), s.name.clone()))
                .collect()
        } else {
            fail(errors, loc, format!("invalid binding selector {select}"));
            return;
        };
        if targets.is_empty() {
            fail(
                errors,
                loc,
                format!("binding {binding} selects no sections"),
            );
            return;
        }
        for target in targets {
            defaults.bind(
                sections.get_mut(&target).unwrap(),
                &field,
                (&value, number),
                mode,
                &definition.location,
                errors,
            );
        }
    }
}

pub(super) fn expand(
    sections: &mut Sections,
    errors: &mut Vec<Diagnostic>,
    private_templates: &BTreeMap<String, bool>,
) {
    let mut defs = Sections::new();
    let meta: Vec<_> = sections
        .keys()
        .filter(|(kind, _)| META.contains(&kind.as_str()))
        .cloned()
        .collect();
    for key in meta {
        defs.insert(key.clone(), sections.remove(&key).unwrap());
    }
    validate_library(&defs, errors);
    if !errors.is_empty() {
        return;
    }
    let mut defaults = Defaults::default();
    let mut host_kinds = BTreeMap::new();
    for (key, def) in &defs {
        if !matches!(def.kind.as_str(), "Preset" | "PresetCompat") {
            continue;
        }
        let kinds = if let Some(field) = def.fields.get("HostKinds") {
            let Ok(kinds) = super::parse::list(&field.value) else {
                fail(errors, &field.location, "invalid HostKinds list");
                continue;
            };
            let unique: BTreeSet<_> = kinds.iter().copied().collect();
            if kinds.is_empty()
                || unique.len() != kinds.len()
                || kinds.iter().any(|kind| !HOST_KINDS.contains(kind))
            {
                fail(
                    errors,
                    &field.location,
                    "HostKinds must contain distinct Entity, Ability, Effect or Locomotor names",
                );
                continue;
            }
            kinds.into_iter().map(str::to_owned).collect()
        } else {
            vec!["Entity".to_owned()]
        };
        host_kinds.insert(key.clone(), kinds);
    }
    let defs = Definitions {
        sections: defs,
        host_kinds,
        private_templates: private_templates.clone(),
    };
    let hosts: Vec<_> = sections
        .values()
        .filter(|s| {
            matches!(
                s.kind.as_str(),
                "Entity" | "Ability" | "Effect" | "Locomotor"
            )
        })
        .map(|s| (s.kind.clone(), s.name.clone()))
        .collect();
    for host in hosts {
        let key = host.clone();
        let explicit = sections.get_mut(&key).unwrap().fields.remove("@Preset");
        let calls = explicit.as_ref().map(|field| {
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
        for (compat_key, compat) in defs
            .sections
            .iter()
            .filter(|(_, s)| s.kind == "PresetCompat")
        {
            let Some(host_kinds) = defs.host_kinds.get(compat_key) else {
                continue;
            };
            if !host_kinds.contains(&host.0) {
                continue;
            }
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
            for (arg, field) in maps {
                if let Some(value) = sections.get_mut(&key).unwrap().fields.remove(field) {
                    args.push((value.value, Some(arg.to_owned()), value.location));
                }
            }
            if let Some((_, _, loc)) = args.first() {
                let loc = loc.clone();
                if calls
                    .as_ref()
                    .is_some_and(|calls| calls.iter().any(|(name, _)| *name == preset))
                {
                    fail(
                        errors,
                        &loc,
                        format!("cannot combine preset {preset} with compatibility fields"),
                    );
                    continue;
                }
                apply(
                    &mut defaults,
                    sections,
                    &defs,
                    errors,
                    &host,
                    (preset, &loc),
                    args,
                );
            }
        }
        if let (Some(field), Some(calls)) = (explicit.as_ref(), calls) {
            for (name, args) in calls {
                apply(
                    &mut defaults,
                    sections,
                    &defs,
                    errors,
                    &host,
                    (name, &field.location),
                    args.into_iter()
                        .map(|(v, k)| (v.into(), k.map(str::to_owned), field.location.clone()))
                        .collect(),
                );
            }
        }
    }
}
