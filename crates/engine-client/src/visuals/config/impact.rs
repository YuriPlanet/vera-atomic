// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Opt-in presentation styles for transient flashes and moving trails.
use super::effects::{self, Trigger};
use crate::ini::{Fields, IniError, diagnostic};
use engine_render_proto::fx::CueKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FlashStyle {
    trigger: Trigger,
    pub color: [u8; 3],
    pub ticks: u16,
    pub strength: u8,
    pub pulse: Option<FlashPulse>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FlashPulse {
    pub color: [u8; 3],
    pub at: u16,
    pub ticks: u16,
    pub strength: u8,
}

impl FlashStyle {
    pub fn matches(self, cue: &CueKind) -> bool {
        effects::cue_owner(cue).0 == self.trigger
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TrailStyle {
    pub color: [u8; 3],
    pub ticks: u16,
    pub width: u8,
    pub spacing: u16,
    pub depth_bias: i16,
}

pub(super) fn flash(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
) -> Result<Option<FlashStyle>, IniError> {
    if !fields.keys().any(|key| key.starts_with("Flash.")) {
        return Ok(None);
    }
    let trigger = effects::trigger(fields, source, section, line, "Flash.Trigger")?;
    let color = effects::color(fields, source, section, "Flash.Color", [255, 180, 80])?;
    let ticks = effects::bounded(fields, source, section, "Flash.Ticks", 4, 1..=120)?;
    let strength = effects::bounded(fields, source, section, "Flash.Strength", 25, 1..=100)?;
    let pulse = if fields.keys().any(|key| key.starts_with("Flash.Pulse")) {
        if !fields.contains_key("Flash.PulseColor") {
            return Err(diagnostic(
                source,
                section,
                line,
                "Flash.PulseColor is required for a flash pulse",
            ));
        }
        let at_line = fields
            .get("Flash.PulseAt")
            .or_else(|| fields.get("Flash.PulseTicks"))
            .map_or(line, |(at, _)| *at);
        let pulse = FlashPulse {
            color: effects::color(fields, source, section, "Flash.PulseColor", [255; 3])?,
            at: effects::bounded(fields, source, section, "Flash.PulseAt", 0, 0..=119)?,
            ticks: effects::bounded(fields, source, section, "Flash.PulseTicks", 1, 1..=120)?,
            strength: effects::bounded(
                fields,
                source,
                section,
                "Flash.PulseStrength",
                100,
                1..=100,
            )?,
        };
        if u32::from(pulse.at) + u32::from(pulse.ticks) > u32::from(ticks) {
            return Err(diagnostic(
                source,
                section,
                at_line,
                "Flash.PulseAt plus Flash.PulseTicks must not exceed Flash.Ticks",
            ));
        }
        Some(pulse)
    } else {
        None
    };
    Ok(Some(FlashStyle {
        trigger,
        color,
        ticks,
        strength,
        pulse,
    }))
}

pub(super) fn trail(
    fields: &mut Fields,
    source: &str,
    section: &str,
) -> Result<Option<TrailStyle>, IniError> {
    if !fields.keys().any(|key| key.starts_with("Trail.")) {
        return Ok(None);
    }
    Ok(Some(TrailStyle {
        color: effects::color(fields, source, section, "Trail.Color", [255, 180, 80])?,
        ticks: effects::bounded(fields, source, section, "Trail.Ticks", 12, 1..=120)?,
        width: effects::bounded(fields, source, section, "Trail.Width", 2, 1..=16)?,
        spacing: effects::bounded(fields, source, section, "Trail.Spacing", 64, 1..=1024)?,
        depth_bias: effects::bounded(fields, source, section, "Trail.DepthBias", 0, -256..=256)?,
    }))
}

/// A generic impulse on a visible cue. The receiver chooses its own mass and damping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImpactStyle {
    trigger: Trigger,
    pub rock: Option<Rock>,
    pub shake: Option<Shake>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rock {
    pub cells: u8,
    pub radians: f32,
    pub falloff: f32,
    pub center_offset: f32,
    pub minimum: f32,
    pub limit: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shake {
    pub amplitude: [[u8; 2]; 2],
    pub ticks: u16,
    pub period: u16,
    pub decay: f32,
}

impl ImpactStyle {
    pub fn matches(self, cue: &CueKind) -> bool {
        effects::cue_owner(cue).0 == self.trigger
    }
}

fn axis(fields: &mut Fields, source: &str, section: &str, key: &str) -> Result<[u8; 2], IniError> {
    let Some((line, text)) = fields.remove(key) else {
        return Ok([0, 0]);
    };
    let limits = text.split_once("..").unwrap_or((&text, &text));
    match (limits.0.trim().parse::<u8>(), limits.1.trim().parse::<u8>()) {
        (Ok(lo), Ok(hi)) if lo <= hi && hi <= 32 => Ok([lo, hi]),
        _ => Err(diagnostic(
            source,
            section,
            line,
            format!("{key} expects pixels or a min..max range within 0..32"),
        )),
    }
}

pub(super) fn reaction(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    primary: bool,
) -> Result<Option<ImpactStyle>, IniError> {
    if !fields.keys().any(|k| k.starts_with("Impact.")) {
        return Ok(None);
    }
    let trigger = effects::trigger(fields, source, section, line, "Impact.Trigger")?;
    if !primary || trigger == Trigger::EntityTransformed {
        return Err(diagnostic(
            source,
            section,
            line,
            "Impact needs a positioned event on a primary Visual",
        ));
    }
    let rock = if fields.contains_key("Impact.Radians") {
        let radians =
            effects::bounded(fields, source, section, "Impact.Radians", 0.0, 0.0001..=2.0)?;
        let cells = effects::bounded(fields, source, section, "Impact.Cells", 0, 0..=8)?;
        let falloff = effects::bounded(fields, source, section, "Impact.Falloff", 0.0, 0.0..=2.0)?;
        let limit = effects::bounded(
            fields,
            source,
            section,
            "Impact.Limit",
            radians,
            0.0001..=2.0,
        )?;
        let minimum =
            effects::bounded(fields, source, section, "Impact.Minimum", 0.0, 0.0..=limit)?;
        let center_offset = effects::bounded(
            fields,
            source,
            section,
            "Impact.CenterOffset",
            0.0,
            0.0..=1.,
        )?;
        Some(Rock {
            cells,
            radians,
            falloff,
            minimum,
            limit,
            center_offset,
        })
    } else {
        None
    };
    let amplitude = [
        axis(fields, source, section, "Impact.ShakeX")?,
        axis(fields, source, section, "Impact.ShakeY")?,
    ];
    let shake = if amplitude.iter().any(|a| a[1] != 0) {
        let ticks = effects::bounded(fields, source, section, "Impact.Ticks", 6, 1..=120)?;
        let period = effects::bounded(fields, source, section, "Impact.Period", 2, 1..=120)?;
        let decay = effects::bounded(fields, source, section, "Impact.Decay", 1., 0.125..=8.)?;
        Some(Shake {
            amplitude,
            ticks,
            period,
            decay,
        })
    } else {
        None
    };
    if rock.is_none() && shake.is_none() {
        return Err(diagnostic(
            source,
            section,
            line,
            "Impact needs a positive shake amplitude or Impact.Radians",
        ));
    }
    Ok(Some(ImpactStyle {
        trigger,
        rock,
        shake,
    }))
}

impl super::VisualConfig {
    pub fn reaction(&self, cue: &CueKind) -> Option<ImpactStyle> {
        self.definition(effects::cue_owner(cue).1)?
            .impact
            .filter(|v| v.matches(cue))
    }
}
