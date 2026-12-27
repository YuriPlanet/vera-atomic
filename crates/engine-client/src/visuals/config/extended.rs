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
    pub ticks: u16,
    pub(crate) at_aim: bool,
    pub shape: LightShape,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LightShape {
    Grid {
        radius: u16,
        color: [u8; 3],
        intensity: u16,
    },
    Mask {
        curve: [u8; 16],
        color: [u8; 3],
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DebrisStyle {
    trigger: Trigger,
    pub count: u8,
    pub(crate) min_count: u8,
    pub(crate) choices: usize,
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
impl super::VisualConfig {
    /// Keep the contact clock and shape common to the host. Only authored
    /// exceptions need a sparse entry, with their curves scaled once at load.
    pub(super) fn bind_pulse_sizes(
        &mut self,
        source: &str,
        entry: &mut crate::ini::Section,
        rules: &engine_schema::Rules,
        symbols: &Symbols,
    ) -> Result<(), IniError> {
        let section = entry.name.as_str();
        let Some(name) = section
            .strip_prefix("VisualEffects:")
            .or_else(|| section.strip_prefix("Visual:"))
            .or_else(|| section.strip_prefix("OptionalVisual:"))
        else {
            return Ok(());
        };
        let fields = &mut entry.fields;
        const PREFIX: &str = "Light.Size.";
        let keys: Vec<_> = fields
            .keys()
            .filter(|k| k.starts_with(PREFIX))
            .cloned()
            .collect();
        for key in keys {
            let (at, value) = fields.remove(&key).expect("collected key");
            let fail = |msg: &str| diagnostic(source, section, at, format!("{key}: {msg}"));
            let subject = symbols
                .template(name)
                .ok_or_else(|| fail("unknown host"))?
                .0;
            let ability = symbols
                .ability(&key[PREFIX.len()..])
                .filter(|ability| {
                    rules.templates()[subject as usize]
                        .abilities
                        .contains(ability)
                })
                .ok_or_else(|| fail("expected a mounted ability"))?;
            if fields
                .get("Light.Trigger")
                .is_none_or(|(_, v)| v != "WeaponFired")
                || !fields.contains_key("Light.Size")
            {
                return Err(fail("requires a WeaponFired contact mask"));
            }
            let base = fields
                .get("Light.Curve")
                .ok_or_else(|| fail("missing Light.Curve"))?;
            let mut variant = Fields::from([
                ("Light.Size".into(), (at, value)),
                ("Light.Curve".into(), base.clone()),
            ]);
            let (curve, _) = mask_curve(&mut variant, source, section, at)?.expect("mask fields");
            self.pulse_sizes.insert((subject, ability.0), curve);
        }
        Ok(())
    }

    pub(super) fn size_for_shot(&self, cue: &CueKind, mut light: LightStyle) -> LightStyle {
        if let CueKind::WeaponFired {
            source_template,
            ability,
            ..
        } = cue
            && let LightShape::Mask { curve, .. } = &mut light.shape
            && let Some(size) = self.pulse_sizes.get(&(*source_template, *ability))
        {
            *curve = *size;
        }
        light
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
    let trigger = effects::trigger(fields, source, section, line, "Light.Trigger")?;
    let at_aim = match fields.remove("Light.Origin") {
        None => false,
        Some((_, v)) if v == "Aim" && trigger == Trigger::WeaponFired => true,
        Some((at, _)) => {
            return Err(diagnostic(
                source,
                section,
                at,
                "Light.Origin=Aim requires WeaponFired",
            ));
        }
    };
    let (shape, ticks) = if let Some((mask, ticks)) = mask_curve(fields, source, section, line)? {
        let color = effects::color(fields, source, section, "Light.Color", [255; 3])?;
        if color == [0; 3] {
            return Err(diagnostic(
                source,
                section,
                line,
                "a contact Light.Color must enable at least one channel",
            ));
        }
        (LightShape::Mask { curve: mask, color }, ticks)
    } else {
        (
            LightShape::Grid {
                radius: effects::bounded(fields, source, section, "Light.Radius", 256, 1..=1024)?,
                color: effects::color(fields, source, section, "Light.Color", [255, 180, 80])?,
                intensity: effects::bounded(
                    fields,
                    source,
                    section,
                    "Light.Intensity",
                    25,
                    0..=200,
                )?,
            },
            effects::bounded(fields, source, section, "Light.Ticks", 8, 1..=600)?,
        )
    };
    Ok(Some(LightStyle {
        trigger,
        at_aim,
        shape,
        ticks,
    }))
}

pub(super) fn mask_curve(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
) -> Result<Option<([u8; 16], u16)>, IniError> {
    if !fields.contains_key("Light.Size") && !fields.contains_key("Light.Curve") {
        return Ok(None);
    }
    let curve = required(fields, source, section, line, "Light.Curve")?;
    let size: u16 = effects::bounded(fields, source, section, "Light.Size", 0, 0..=63)?;
    if size == 0 {
        return Err(diagnostic(
            source,
            section,
            line,
            "Light.Curve requires Light.Size=1..63",
        ));
    }
    let mut mask = [0u8; 16];
    let mut ticks = 0;
    for (index, value) in curve.split(',').enumerate() {
        let Some(slot) = mask.get_mut(index) else {
            return Err(diagnostic(
                source,
                section,
                line,
                "Light.Curve exceeds 16 frames",
            ));
        };
        let Some(v) = value.trim().parse::<u16>().ok().filter(|v| *v <= 64) else {
            return Err(diagnostic(
                source,
                section,
                line,
                "Light.Curve samples must be 0..64",
            ));
        };
        if v > 0 {
            *slot = 1 + ((v * size) / 64) as u8;
        }
        ticks += 1;
    }
    if mask == [0; 16] {
        return Err(diagnostic(
            source,
            section,
            line,
            "Light.Curve has no light samples",
        ));
    }
    Ok(Some((mask, ticks)))
}

pub(super) fn debris(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    symbols: &Symbols,
    catalog: &mut super::fragments::Catalog,
) -> Result<Option<DebrisStyle>, IniError> {
    if !fields.keys().any(|key| key.starts_with("Debris.")) {
        return Ok(None);
    }
    let trigger = effects::trigger(fields, source, section, line, "Debris.Trigger")?;
    let choices = catalog.bind(fields, source, section, line, symbols)?;
    let count = effects::bounded(fields, source, section, "Debris.Count", 2, 1..=64)?;
    let min_count = effects::bounded(fields, source, section, "Debris.MinCount", count, 0..=count)?;
    Ok(Some(DebrisStyle {
        trigger,
        count,
        min_count,
        choices,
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
