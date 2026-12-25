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

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Ramp {
    pub rise: u8,
    pub fall: u8,
}

impl Ramp {
    fn alpha(self, value: i64) -> f32 {
        let rise = i64::from(self.rise);
        let total = rise + i64::from(self.fall);
        let value = value.clamp(0, total);
        if value <= rise {
            value as f32 / rise as f32
        } else {
            (total - value) as f32 / i64::from(self.fall) as f32
        }
    }
}

pub(super) fn ramp(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    key: &Switch,
) -> Result<Option<Ramp>, IniError> {
    let Some((at, value)) = fields.remove("When.Ramp") else {
        return Ok(None);
    };
    if !matches!(key, Switch::Counter(_)) {
        return Err(diagnostic(
            source,
            section,
            at,
            "When.Ramp requires When.GlobalCounter",
        ));
    }
    let mut parts = value.split(',').map(str::trim);
    let parse = |part: Option<&str>| {
        part.and_then(|v| v.parse::<u8>().ok())
            .filter(|v| *v > 0)
            .ok_or_else(|| diagnostic(source, section, at, "When.Ramp expects rise,fall ticks"))
    };
    let rise = parse(parts.next())?;
    let fall = parse(parts.next())?;
    if parts.next().is_some() || i32::from(rise) + i32::from(fall) > 255 {
        return Err(diagnostic(
            source,
            section,
            at,
            "When.Ramp expects two positive ticks totalling at most 255",
        ));
    }
    let _ = line;
    Ok(Some(Ramp { rise, fall }))
}

impl super::VisualConfig {
    /// Only global signals are eligible. No entity or fog queries.
    pub fn scene_override(&self, sim: &engine_sim::Sim) -> Option<Lighting> {
        self.scene_override_over(sim, Lighting::default())
    }

    /// Like [`Self::scene_override`], with ramped profiles blended over `base`.
    /// Static profiles keep their historical absolute override behavior.
    pub fn scene_override_over(&self, sim: &engine_sim::Sim, base: Lighting) -> Option<Lighting> {
        use engine_sim::ScopeTarget::Global;
        self.scenes
            .values()
            .rev()
            .find_map(|&(key, ramp, profile)| {
                let (active, value) = match key {
                    Switch::Tag(id) => (sim.has_tag(Global, id), 0),
                    Switch::Counter(id) => match sim.counter(Global, id) {
                        Some(v) if v > 0 => (true, v),
                        _ => (false, 0),
                    },
                };
                if !active {
                    return None;
                }
                let Some(ramp) = ramp else {
                    return Some(profile);
                };
                let alpha = ramp.alpha(value);
                (alpha > 0.).then(|| blend(base, profile, alpha))
            })
    }
}

fn blend(base: Lighting, target: Lighting, t: f32) -> Lighting {
    if t >= 1. {
        return target;
    }
    let mix = |a: f32, b: f32| a + (b - a) * t;
    Lighting {
        ambient: mix(base.ambient, target.ambient),
        rgb: [
            mix(base.rgb[0], target.rgb[0]),
            mix(base.rgb[1], target.rgb[1]),
            mix(base.rgb[2], target.rgb[2]),
        ],
        ground: mix(base.ground, target.ground),
        level: mix(base.level, target.level),
    }
}
