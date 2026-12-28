// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Visible activity comes from a committed visitor or a public clock.
use super::*;
use engine_schema::{RuleKind, SourceOp, UiBindingId};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) enum ActivitySource {
    Service(TagId),
    PublicTimer(UiBindingId, u64),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Trigger {
    pub source: ActivitySource,
    /// An unqualified loop spans the active interval. The two edges start
    /// one-shot strips, subject to the usual layer priority.
    pub edge: Option<bool>,
}

fn public_timer(
    name: &str,
    remaining: &str,
    symbols: &Symbols,
    rules: &Rules,
) -> Option<ActivitySource> {
    let binding = symbols
        .iter()
        .find(|s| s.kind == RuleKind::UiBinding && s.name == name)?;
    let SourceOp::PublicTimer(ability, ordinal, ..) =
        rules.ui_bindings.get(binding.id as usize)?.source?
    else {
        return None;
    };
    let (_, _, total) = rules
        .abilities
        .get(ability.0 as usize)?
        .observable_reset(&rules.cast_steps, std::num::NonZeroU8::new(ordinal)?)?;
    let threshold = remaining.parse::<u64>().ok()?;
    (threshold < total).then_some(ActivitySource::PublicTimer(
        UiBindingId(binding.id),
        threshold,
    ))
}

pub(super) fn read(
    fields: &mut Fields,
    source: &str,
    section: &str,
    symbols: &Symbols,
    rules: &Rules,
    playback: Playback,
) -> Result<Option<Trigger>, IniError> {
    let (field, line, value) = if let Some((line, value)) = fields.remove("When.ServiceClient") {
        ("When.ServiceClient", line, value)
    } else if let Some((line, value)) = fields.remove("When.PublicTimer") {
        ("When.PublicTimer", line, value)
    } else {
        return Ok(None);
    };
    let invalid = || {
        diagnostic(
            source,
            section,
            line,
            format!(
                "{field} requires a valid source and Begin or End with one-shot playback, or Active with Playback=Loop"
            ),
        )
    };
    let mut args = value.split(',').map(str::trim);
    let name = args.next().ok_or_else(invalid)?;
    let input = if field == "When.ServiceClient" {
        ActivitySource::Service(symbols.tag(name).ok_or_else(invalid)?)
    } else {
        public_timer(name, args.next().ok_or_else(invalid)?, symbols, rules)
            .ok_or_else(|| diagnostic(source, section, line,
                "When.PublicTimer requires a PublicTimer binding and a remaining frame count below its reset duration"))?
    };
    let edge = match (args.next(), playback) {
        (Some("Begin"), p) if p.hides_on_end() => Some(true),
        (Some("End"), p) if p.hides_on_end() => Some(false),
        (Some("Active"), Playback::Loop) => None,
        _ => return Err(invalid()),
    };
    if args.next().is_some() {
        return Err(invalid());
    }
    for key in [
        "When.PublicTimer",
        "When.Delivery",
        "When.Servicing",
        "When.Unloading",
        "When.DescentAge",
        "When.Charging",
        "Idle.CycleByRate",
    ] {
        if fields.contains_key(key) {
            return Err(diagnostic(
                source,
                section,
                line,
                format!("{field} cannot share its clock with {key}"),
            ));
        }
    }
    Ok(Some(Trigger {
        source: input,
        edge,
    }))
}
