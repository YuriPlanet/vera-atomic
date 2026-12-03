// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional presentation-only effects driven by authored simulation tags.
use super::effects::{self, Trigger};
use crate::ini::{Fields, IniError, diagnostic, required};
use engine_render_proto::fx::CueKind;
use engine_schema::{Symbols, TagId};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StateTint {
    pub tag: TagId,
    pub multiplier: [f32; 3],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LightStyle {
    trigger: Trigger,
    pub radius: u16,
    pub ticks: u16,
    pub color: [u8; 3],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DebrisStyle {
    trigger: Trigger,
    pub template: u32,
    pub count: u8,
    pub ticks: u16,
    pub speed: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ExtendedVisual {
    pub tint: Option<StateTint>,
    pub light: Option<LightStyle>,
    pub debris: Option<DebrisStyle>,
}

impl LightStyle {
    pub fn matches(self, cue: &CueKind) -> bool {
        effects::cue_owner(cue).0 == self.trigger
    }
}
impl DebrisStyle {
    pub fn matches(self, cue: &CueKind) -> bool {
        effects::cue_owner(cue).0 == self.trigger
    }
}

pub(super) fn light(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
) -> Result<Option<LightStyle>, IniError> {
    if !fields.keys().any(|key| key.starts_with("Light.")) {
        return Ok(None);
    }
    Ok(Some(LightStyle {
        trigger: effects::trigger(fields, source, section, line, "Light.Trigger")?,
        radius: effects::bounded(fields, source, section, "Light.Radius", 256, 1..=1024)?,
        ticks: effects::bounded(fields, source, section, "Light.Ticks", 8, 1..=600)?,
        color: effects::color(fields, source, section, "Light.Color", [255, 180, 80])?,
    }))
}

pub(super) fn debris(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    symbols: &Symbols,
) -> Result<Option<DebrisStyle>, IniError> {
    if !fields.keys().any(|key| key.starts_with("Debris.")) {
        return Ok(None);
    }
    let trigger = effects::trigger(fields, source, section, line, "Debris.Trigger")?;
    let at = fields.get("Debris.Visual").map_or(line, |(at, _)| *at);
    let name = required(fields, source, section, line, "Debris.Visual")?;
    let template = symbols
        .template(&name)
        .ok_or_else(|| diagnostic(source, section, at, "unknown Debris.Visual template"))?
        .0;
    Ok(Some(DebrisStyle {
        trigger,
        template,
        count: effects::bounded(fields, source, section, "Debris.Count", 2, 1..=8)?,
        ticks: effects::bounded(fields, source, section, "Debris.Ticks", 30, 1..=300)?,
        speed: effects::bounded(fields, source, section, "Debris.Speed", 16, 1..=128)?,
    }))
}

pub(super) fn state_tint(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    symbols: &Symbols,
) -> Result<Option<StateTint>, IniError> {
    if !fields.keys().any(|key| key.starts_with("Tint.")) {
        return Ok(None);
    }
    let at = fields.get("Tint.Tag").map_or(line, |(at, _)| *at);
    let name = required(fields, source, section, line, "Tint.Tag")?;
    let tag = symbols
        .tag(&name)
        .ok_or_else(|| diagnostic(source, section, at, "unknown Tint.Tag"))?;
    let at = fields.get("Tint.Color").map_or(line, |(at, _)| *at);
    let value = required(fields, source, section, line, "Tint.Color")?;
    let rgb = super::effects::rgb_hex(&value)
        .ok_or_else(|| diagnostic(source, section, at, "Tint.Color requires an RGB hex color"))?;
    let strength = if let Some((at, value)) = fields.remove("Tint.Strength") {
        value
            .parse::<f32>()
            .ok()
            .filter(|value| value.is_finite() && (0.0..=1.0).contains(value))
            .ok_or_else(|| {
                diagnostic(source, section, at, "Tint.Strength must be between 0 and 1")
            })?
    } else {
        1.0
    };
    Ok(Some(StateTint {
        tag,
        multiplier: rgb.map(|value| 1.0 - strength + strength * f32::from(value) / 255.0),
    }))
}
