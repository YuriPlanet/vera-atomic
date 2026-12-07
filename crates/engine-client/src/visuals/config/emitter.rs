// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only, explicitly authored continuous particle emitters.
use super::effects;
use crate::ini::{Fields, IniError, Section, diagnostic, required};
use engine_schema::{Rules, Symbols, TagId};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EmitterMode {
    Point,
    Aim,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OffsetFacing {
    World,
    Body,
    Turret,
    Target,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EmitterStyle {
    pub name: String,
    pub mode: EmitterMode,
    pub tag: Option<TagId>,
    pub health_below: Option<u8>,
    pub period: u16,
    pub count: u8,
    pub lifetime: u16,
    pub color: [u8; 3],
    /// Forward, lateral and height in leptons, rotated by the selected facing.
    pub offset: [i16; 3],
    pub offset_facing: OffsetFacing,
    /// World-space velocity in leptons per frame.
    pub velocity: [i16; 3],
    /// Additional velocity towards the target, in leptons per frame.
    pub speed: u16,
    /// Start and end on the source-target line, in thousandths.
    pub along: [u16; 2],
}

fn vector<T: std::str::FromStr, const N: usize>(
    fields: &mut Fields,
    source: &str,
    section: &str,
    key: &str,
    default: [T; N],
) -> Result<[T; N], IniError> {
    let Some((line, text)) = fields.remove(key) else {
        return Ok(default);
    };
    text.split(',')
        .map(|value| value.trim().parse::<T>())
        .collect::<Result<Vec<_>, _>>()
        .ok()
        .and_then(|values| values.try_into().ok())
        .ok_or_else(|| {
            diagnostic(
                source,
                section,
                line,
                format!("{key} requires {N} integers"),
            )
        })
}

pub(super) fn compile(
    source: &str,
    sections: Vec<Section>,
    rules: &Rules,
    symbols: &Symbols,
) -> Result<Vec<Vec<EmitterStyle>>, IniError> {
    let mut result = vec![Vec::new(); rules.templates().len()];
    for mut entry in sections {
        let section = entry.name.as_str();
        let remainder = section.strip_prefix("Emitter:").unwrap_or_default();
        let (template, name) = remainder
            .split_once(':')
            .filter(|(template, name)| {
                !template.is_empty() && !name.is_empty() && !name.contains(':')
            })
            .ok_or_else(|| {
                diagnostic(
                    source,
                    section,
                    entry.line,
                    "Emitter requires template and name",
                )
            })?;
        let template = symbols
            .template(template)
            .ok_or_else(|| diagnostic(source, section, entry.line, "unknown Emitter template"))?;
        let fields = &mut entry.fields;
        let mode = match required(fields, source, section, entry.line, "Mode")?.as_str() {
            "Point" => EmitterMode::Point,
            "Aim" => EmitterMode::Aim,
            _ => {
                return Err(diagnostic(
                    source,
                    section,
                    entry.line,
                    "Mode must be Point or Aim",
                ));
            }
        };
        let tag = fields
            .remove("Tag")
            .map(|(line, value)| {
                symbols
                    .tag(&value)
                    .ok_or_else(|| diagnostic(source, section, line, "unknown Emitter Tag"))
            })
            .transpose()?;
        let health_below = fields
            .remove("HealthBelow")
            .map(|(line, value)| {
                value
                    .parse::<u8>()
                    .ok()
                    .filter(|value| *value <= 100)
                    .ok_or_else(|| diagnostic(source, section, line, "HealthBelow must be 0..100"))
            })
            .transpose()?;
        let period = effects::bounded(fields, source, section, "Period", 4, 1..=600)?;
        let count = effects::bounded(fields, source, section, "Count", 1, 1..=16)?;
        let lifetime = effects::bounded(fields, source, section, "Lifetime", 30, 1..=600)?;
        let color = effects::color(fields, source, section, "Color", [160, 160, 160])?;
        let offset = vector(fields, source, section, "Offset", [0_i16; 3])?;
        let offset_facing = match fields
            .remove("OffsetFacing")
            .map(|(_, value)| value)
            .as_deref()
            .unwrap_or("Body")
        {
            "World" => OffsetFacing::World,
            "Body" => OffsetFacing::Body,
            "Turret" => OffsetFacing::Turret,
            "Target" if mode == EmitterMode::Aim => OffsetFacing::Target,
            _ => {
                return Err(diagnostic(
                    source,
                    section,
                    entry.line,
                    "OffsetFacing must be World, Body, Turret or Target (Aim only)",
                ));
            }
        };
        let velocity = vector(fields, source, section, "Velocity", [0_i16, 0, 4])?;
        if mode == EmitterMode::Point {
            for key in ["Speed", "Along"] {
                if let Some((line, _)) = fields.get(key) {
                    return Err(diagnostic(
                        source,
                        section,
                        *line,
                        format!("{key} requires Mode=Aim"),
                    ));
                }
            }
        }
        let speed = effects::bounded(fields, source, section, "Speed", 0, 0..=256)?;
        let along = vector(fields, source, section, "Along", [0_u16, 1000])?;
        if offset
            .iter()
            .chain(&velocity)
            .any(|value| value.unsigned_abs() > 4096)
            || along[0] > along[1]
            || along[1] > 1000
        {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "Offset/Velocity must be within +/-4096 and Along ordered within 0..1000",
            ));
        }
        if let Some((key, (line, _))) = fields.iter().next() {
            return Err(diagnostic(
                source,
                section,
                *line,
                format!("unknown field {key}"),
            ));
        }
        let entries = &mut result[template.0 as usize];
        if entries.len() >= 16 {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "maximum 16 emitters per template",
            ));
        }
        entries.push(EmitterStyle {
            name: name.to_owned(),
            mode,
            tag,
            health_below,
            period,
            count,
            lifetime,
            color,
            offset,
            offset_facing,
            velocity,
            speed,
            along,
        });
    }
    for entries in &mut result {
        entries.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    }
    Ok(result)
}
