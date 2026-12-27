// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::ini::{Fields, IniError, diagnostic, required};
use engine_render_proto::fx::CueKind;
use std::str::FromStr;

pub(super) fn flag(
    fields: &mut Fields,
    source: &str,
    section: &str,
    key: &str,
) -> Result<bool, IniError> {
    let Some((line, value)) = fields.remove(key) else {
        return Ok(false);
    };
    match value.as_str() {
        "yes" => Ok(true),
        "no" => Ok(false),
        _ => Err(diagnostic(
            source,
            section,
            line,
            format!("{key} must be yes or no"),
        )),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Recoil {
    pub distance_leptons: u16,
    pub compress_ticks: u16,
    pub hold_ticks: u16,
    pub ticks: u16,
}

impl Recoil {
    pub fn duration(self) -> u64 {
        u64::from(self.compress_ticks) + u64::from(self.hold_ticks) + u64::from(self.ticks)
    }

    pub fn travel_cells(self, age: u64) -> f32 {
        let compressed = u64::from(self.compress_ticks);
        let recover = compressed + u64::from(self.hold_ticks);
        let fraction = if age < compressed {
            age as f32 / compressed as f32
        } else if age < recover {
            1.
        } else {
            self.duration().saturating_sub(age) as f32 / f32::from(self.ticks)
        };
        f32::from(self.distance_leptons) * fraction / 256.
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParticleStyle {
    pub count: u8,
    pub ticks: u16,
    pub speed_leptons: u16,
    pub color: [u8; 3],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SmudgeStyle {
    pub radius_leptons: u16,
    pub ticks: u16,
    pub color: [u8; 3],
    pub width: u8,
    pub height: u8,
}

#[cfg(feature = "window")]
impl SmudgeStyle {
    pub(crate) fn opacity(self, age: u64) -> f32 {
        if self.ticks == 0 {
            1.0
        } else {
            (1.0 - age as f32 / f32::from(self.ticks)).max(0.0)
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Triggered<T> {
    trigger: Trigger,
    style: T,
}

impl<T> Triggered<T> {
    pub(super) fn matching(self, trigger: Trigger) -> Option<T> {
        (self.trigger == trigger).then_some(self.style)
    }
}

/// These are presentation trigger names and carry no simulation behavior.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Trigger {
    Distributed,
    Assisted,
    ChargeStarted,
    ChargeReady,
    ChargeInterrupted,
    WeaponFired,
    ProjectileLaunched,
    ProjectileArrived,
    EntityDestroyed,
    DamageApplied,
    Emitted,
    UnitProduced,
    BlueprintPlaced,
    EntityTransformed,
}

pub(super) fn cue_owner(cue: &CueKind) -> (Trigger, u32) {
    use engine_render_proto::fx::ChargePhase;
    match *cue {
        CueKind::Distributed {
            source_template, ..
        } => (Trigger::Distributed, source_template),
        CueKind::Assisted {
            source_template, ..
        } => (Trigger::Assisted, source_template),
        CueKind::Charge {
            source_template,
            phase,
            ..
        } => (
            match phase {
                ChargePhase::Started => Trigger::ChargeStarted,
                ChargePhase::Ready => Trigger::ChargeReady,
                ChargePhase::Interrupted => Trigger::ChargeInterrupted,
            },
            source_template,
        ),
        CueKind::WeaponFired {
            source_template, ..
        } => (Trigger::WeaponFired, source_template),
        CueKind::ProjectileLaunched { template, .. } => (Trigger::ProjectileLaunched, template),
        CueKind::ProjectileArrived { template, .. } => (Trigger::ProjectileArrived, template),
        CueKind::EntityDestroyed { template, .. } => (Trigger::EntityDestroyed, template),
        CueKind::DamageApplied { template, .. } => (Trigger::DamageApplied, template),
        CueKind::Emitted { template, .. } => (Trigger::Emitted, template),
        CueKind::UnitProduced { template, .. } => (Trigger::UnitProduced, template),
        CueKind::BlueprintPlaced { template, .. } => (Trigger::BlueprintPlaced, template),
        CueKind::EntityTransformed { new_template, .. } => {
            (Trigger::EntityTransformed, new_template)
        }
    }
}

pub(super) fn trigger(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    key: &str,
) -> Result<Trigger, IniError> {
    let at = fields.get(key).map_or(line, |(at, _)| *at);
    let value = required(fields, source, section, line, key)?;
    match value.as_str() {
        "Distributed" => Ok(Trigger::Distributed),
        "Assisted" => Ok(Trigger::Assisted),
        "ChargeStarted" => Ok(Trigger::ChargeStarted),
        "ChargeReady" => Ok(Trigger::ChargeReady),
        "ChargeInterrupted" => Ok(Trigger::ChargeInterrupted),
        "WeaponFired" => Ok(Trigger::WeaponFired),
        "ProjectileLaunched" => Ok(Trigger::ProjectileLaunched),
        "ProjectileArrived" => Ok(Trigger::ProjectileArrived),
        "EntityDestroyed" => Ok(Trigger::EntityDestroyed),
        "DamageApplied" => Ok(Trigger::DamageApplied),
        "Emitted" => Ok(Trigger::Emitted),
        "UnitProduced" => Ok(Trigger::UnitProduced),
        "BlueprintPlaced" => Ok(Trigger::BlueprintPlaced),
        _ => Err(diagnostic(
            source,
            section,
            at,
            format!("unknown {key} cue {value}"),
        )),
    }
}

pub(super) fn bounded<T: Copy + FromStr + PartialOrd + std::fmt::Display>(
    fields: &mut Fields,
    source: &str,
    section: &str,
    key: &str,
    default: T,
    range: std::ops::RangeInclusive<T>,
) -> Result<T, IniError> {
    let Some((at, value)) = fields.remove(key) else {
        return Ok(default);
    };
    value
        .parse::<T>()
        .ok()
        .filter(|value| range.contains(value))
        .ok_or_else(|| {
            diagnostic(
                source,
                section,
                at,
                format!(
                    "{key} must be between {} and {}",
                    range.start(),
                    range.end()
                ),
            )
        })
}

pub(super) fn rgb_hex(value: &str) -> Option<[u8; 3]> {
    let hex = value.strip_prefix('#').unwrap_or(value);
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let color = u32::from_str_radix(hex, 16).ok()?;
    Some([(color >> 16) as u8, (color >> 8) as u8, color as u8])
}

pub(super) fn color(
    fields: &mut Fields,
    source: &str,
    section: &str,
    key: &str,
    default: [u8; 3],
) -> Result<[u8; 3], IniError> {
    let Some((at, value)) = fields.remove(key) else {
        return Ok(default);
    };
    rgb_hex(&value).ok_or_else(|| {
        diagnostic(
            source,
            section,
            at,
            format!("{key} requires an RGB hex color"),
        )
    })
}

pub(super) fn particles(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
) -> Result<Option<Triggered<ParticleStyle>>, IniError> {
    if !fields.keys().any(|key| key.starts_with("Particle.")) {
        return Ok(None);
    }
    let trigger = trigger(fields, source, section, line, "Particle.Trigger")?;
    let style = ParticleStyle {
        count: bounded(fields, source, section, "Particle.Count", 4, 1..=16)?,
        ticks: bounded(fields, source, section, "Particle.Ticks", 8, 1..=600)?,
        speed_leptons: bounded(fields, source, section, "Particle.Speed", 24, 1..=256)?,
        color: color(fields, source, section, "Particle.Color", [255, 212, 120])?,
    };
    Ok(Some(Triggered { trigger, style }))
}

pub(super) fn smudge(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
) -> Result<Option<Triggered<SmudgeStyle>>, IniError> {
    if !fields.keys().any(|key| key.starts_with("Smudge.")) {
        return Ok(None);
    }
    let trigger = trigger(fields, source, section, line, "Smudge.Trigger")?;
    let style = smudge_style(fields, source, section)?;
    Ok(Some(Triggered { trigger, style }))
}

pub(super) fn smudge_style(
    fields: &mut Fields,
    source: &str,
    section: &str,
) -> Result<SmudgeStyle, IniError> {
    Ok(SmudgeStyle {
        radius_leptons: bounded(fields, source, section, "Smudge.Radius", 36, 1..=125)?,
        ticks: bounded(fields, source, section, "Smudge.Ticks", 60, 0..=3600)?,
        color: color(fields, source, section, "Smudge.Color", [40, 32, 24])?,
        width: bounded(fields, source, section, "Smudge.Width", 1, 1..=8)?,
        height: bounded(fields, source, section, "Smudge.Height", 1, 1..=8)?,
    })
}

pub(super) fn recoil(
    fields: &mut Fields,
    source: &str,
    section: &str,
) -> Result<Option<Recoil>, IniError> {
    if !fields.keys().any(|key| key.starts_with("Recoil.")) {
        return Ok(None);
    }
    Ok(Some(Recoil {
        distance_leptons: bounded(fields, source, section, "Recoil.Distance", 24, 1..=256)?,
        compress_ticks: bounded(fields, source, section, "Recoil.CompressTicks", 0, 0..=256)?,
        hold_ticks: bounded(fields, source, section, "Recoil.HoldTicks", 0, 0..=256)?,
        ticks: bounded(fields, source, section, "Recoil.Ticks", 3, 1..=256)?,
    }))
}
