// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Strict Atomic-authored scene lighting, independent of the source map.
use crate::{
    ini::{Fields, IniError, diagnostic},
    lighting::Lighting,
};

pub(super) fn compile(
    fields: &mut Fields,
    source: &str,
    section: &str,
) -> Result<Lighting, IniError> {
    let mut result = Lighting::default();
    let [red, green, blue] = &mut result.rgb;
    for (key, target) in [
        ("Ambient", &mut result.ambient),
        ("Red", red),
        ("Green", green),
        ("Blue", blue),
        ("Ground", &mut result.ground),
        ("Level", &mut result.level),
    ] {
        if let Some((line, value)) = fields.remove(key) {
            *target = value
                .parse::<f32>()
                .ok()
                .filter(|value| value.is_finite() && (-2.0..=2.0).contains(value))
                .ok_or_else(|| {
                    diagnostic(
                        source,
                        section,
                        line,
                        format!("{key} must be a finite value in -2..=2"),
                    )
                })?;
        }
    }
    Ok(result)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Switch {
    Tag(engine_schema::TagId),
    Counter(engine_schema::CounterId),
}

pub(super) fn switch(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    symbols: &engine_schema::Symbols,
    rules: &engine_schema::Rules,
) -> Result<Switch, IniError> {
    match (
        fields.remove("When.GlobalTag"),
        fields.remove("When.GlobalCounter"),
    ) {
        (Some((n, name)), None) => symbols
            .tag(&name)
            .map(Switch::Tag)
            .ok_or_else(|| diagnostic(source, section, n, "unknown global tag")),
        (None, Some((n, name))) => symbols
            .counter(&name)
            .filter(|id| rules.counters()[id.0 as usize].scope == engine_schema::Scope::Global)
            .map(Switch::Counter)
            .ok_or_else(|| diagnostic(source, section, n, "expected global counter")),
        _ => Err(diagnostic(
            source,
            section,
            line,
            "expected one global lighting condition",
        )),
    }
}

impl super::VisualConfig {
    /// Only global signals are eligible. No entity or fog queries.
    pub fn scene_override(&self, sim: &engine_sim::Sim) -> Option<Lighting> {
        use engine_sim::ScopeTarget::Global;
        self.scenes.values().rev().find_map(|&(key, profile)| {
            let active = match key {
                Switch::Tag(id) => sim.has_tag(Global, id),
                Switch::Counter(id) => sim.counter(Global, id).is_some_and(|v| v > 0),
            };
            active.then_some(profile)
        })
    }
}
