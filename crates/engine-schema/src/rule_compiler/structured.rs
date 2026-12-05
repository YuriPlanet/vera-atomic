// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Structured lower-priority fields merged into the normal layered compiler.

use super::{Diagnostic, Field, Section, Sections, SourceLocation, error, schema};
use std::collections::{BTreeMap, BTreeSet};

/// One rule field from a caller-owned source. Authored INI layers override it.
#[derive(Clone, Copy, Debug)]
pub struct RuleField<'a> {
    pub kind: &'a str,
    pub name: &'a str,
    pub key: &'a str,
    pub value: &'a str,
    pub source: &'a str,
    pub line: usize,
}

pub(super) fn merge(
    defaults: &[RuleField<'_>],
    sections: &mut Sections,
    errors: &mut Vec<Diagnostic>,
) {
    let mut seen = BTreeSet::new();
    for field in defaults {
        let label = format!("{}:{}", field.kind, field.name);
        let valid_kind = schema::kind(field.kind).is_some()
            || matches!(
                field.kind,
                "Preset" | "PresetSection" | "PresetBinding" | "PresetCompat" | "EntityDefaults"
            );
        let singleton_ok = !matches!(
            field.kind,
            "EntityDefaults" | "ElevationModel" | "Pathfinding"
        ) || field.name == "Global";
        let valid_field = !field.key.trim().is_empty()
            && !field.key.contains(['=', ';', '\r', '\n'])
            && !field.value.contains([';', '\r', '\n'])
            && !field.source.trim().is_empty()
            && field.line != 0;
        if !valid_kind || !singleton_ok || !crate::named(field.name) || !valid_field {
            errors.push(error(
                field.source,
                &label,
                field.line,
                "invalid structured rule field",
            ));
            continue;
        }
        let id = (field.kind.to_owned(), field.name.to_owned());
        let key = field.key.trim();
        if !seen.insert((id.clone(), key.to_owned())) {
            errors.push(error(
                field.source,
                &label,
                field.line,
                "duplicate structured rule field",
            ));
            continue;
        }
        let location = SourceLocation {
            source: field.source.into(),
            section: label,
            line: field.line,
        };
        let section = sections.entry(id).or_insert_with(|| Section {
            kind: field.kind.into(),
            name: field.name.into(),
            location: location.clone(),
            fields: BTreeMap::new(),
        });
        section
            .fields
            .entry(key.to_owned())
            .or_insert_with(|| Field {
                value: field.value.trim().into(),
                location,
                is_default: true,
            });
    }
}
