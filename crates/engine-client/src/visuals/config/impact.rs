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
    }))
}
