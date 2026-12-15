// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Named client-only beam styles and explicit ability bindings.
use super::effects;
use crate::ini::{Fields, IniError, Section, diagnostic, required};
use engine_schema::{RuleKind, Rules, Symbols};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BeamKind {
    Electric,
    Laser,
    Radiation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BeamStyle {
    pub kind: BeamKind,
    pub color: [u8; 3],
    pub core: [u8; 3],
    pub spread: [u8; 3],
    pub strands: u8,
    pub ticks: u16,
    pub target_height: u16,
    pub width: u8,
    pub segments: u8,
    pub amplitude: u16,
    pub ground_radius: u8,
    pub ground_ticks: u16,
    pub ground_color: [u8; 3],
    pub ground_opacity: u8,
}

pub(super) fn compile(
    source: &str,
    entries: Vec<Section>,
) -> Result<BTreeMap<String, BeamStyle>, IniError> {
    let mut styles = BTreeMap::new();
    for mut entry in entries {
        let section = entry.name.as_str();
        let name = section.strip_prefix("BeamVisual:").unwrap_or_default();
        if name.is_empty() || name.contains(':') {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "invalid BeamVisual name",
            ));
        }
        let fields = &mut entry.fields;
        let kind = match required(fields, source, section, entry.line, "Kind")?.as_str() {
            "Electric" => BeamKind::Electric,
            "Laser" => BeamKind::Laser,
            "Radiation" => BeamKind::Radiation,
            _ => {
                return Err(diagnostic(
                    source,
                    section,
                    entry.line,
                    "Kind must be Electric, Laser or Radiation",
                ));
            }
        };
        if kind != BeamKind::Radiation && fields.keys().any(|key| key.starts_with("Ground")) {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "Ground settings require Radiation",
            ));
        }
        let has_ground_details = ["GroundTicks", "GroundColor", "GroundOpacity"]
            .iter()
            .any(|key| fields.contains_key(*key));
        if kind == BeamKind::Laser
            && (fields.contains_key("Color") || fields.contains_key("CoreColor"))
        {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "Laser uses InnerColor and OuterColor",
            ));
        }
        if kind != BeamKind::Laser
            && ["InnerColor", "OuterColor", "OuterSpread"]
                .iter()
                .any(|key| fields.contains_key(*key))
        {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "laser color settings require Laser",
            ));
        }
        if kind != BeamKind::Electric && fields.contains_key("Strands") {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "Strands requires Electric",
            ));
        }
        let (color, core, spread) = if kind == BeamKind::Laser {
            (
                effects::color(fields, source, section, "OuterColor", [255, 48, 24])?,
                effects::color(fields, source, section, "InnerColor", [255; 3])?,
                effects::color(fields, source, section, "OuterSpread", [0; 3])?,
            )
        } else {
            (
                effects::color(fields, source, section, "Color", [80, 200, 255])?,
                effects::color(fields, source, section, "CoreColor", [255; 3])?,
                [0; 3],
            )
        };
        let style = BeamStyle {
            target_height: effects::bounded(fields, source, section, "TargetHeight", 0, 0..=4096)?,
            kind,
            color,
            core,
            spread,
            strands: effects::bounded(fields, source, section, "Strands", 3, 1..=8)?,
            ticks: effects::bounded(fields, source, section, "Ticks", 12, 1..=600)?,
            width: effects::bounded(fields, source, section, "Width", 2, 1..=16)?,
            segments: effects::bounded(fields, source, section, "Segments", 8, 1..=32)?,
            amplitude: effects::bounded(fields, source, section, "Amplitude", 8, 0..=512)?,
            ground_radius: effects::bounded(fields, source, section, "GroundRadius", 0, 0..=8)?,
            ground_ticks: effects::bounded(fields, source, section, "GroundTicks", 60, 1..=3600)?,
            ground_color: effects::color(fields, source, section, "GroundColor", [0, 255, 0])?,
            ground_opacity: effects::bounded(
                fields,
                source,
                section,
                "GroundOpacity",
                50,
                1..=100,
            )?,
        };
        if style.ground_radius == 0 && has_ground_details {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "Ground settings require a positive GroundRadius",
            ));
        }
        if let Some((key, (at, _))) = fields.iter().next() {
            return Err(diagnostic(
                source,
                section,
                *at,
                format!("unknown field {key}"),
            ));
        }
        if styles.insert(name.to_ascii_lowercase(), style).is_some() {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "duplicate BeamVisual",
            ));
        }
    }
    Ok(styles)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Binding {
    Fire,
    Assist,
}

pub(super) fn bindings(
    fields: &mut Fields,
    source: &str,
    section: &str,
    rules: &Rules,
    symbols: &Symbols,
    template: usize,
    layer: bool,
) -> Result<BTreeMap<(u32, Binding), String>, IniError> {
    let mut output = BTreeMap::new();
    let keys: Vec<_> = fields
        .keys()
        .filter(|key| key.starts_with("FireEffect.") || key.starts_with("AssistEffect."))
        .cloned()
        .collect();
    for key in keys {
        let (line, name) = fields.remove(&key).expect("collected key");
        if layer || name.is_empty() || name.contains(':') {
            return Err(diagnostic(
                source,
                section,
                line,
                "FireEffect requires a primary visual and a named BeamVisual",
            ));
        }
        let (prefix, ability) = key.split_once('.').unwrap();
        let trigger = if prefix == "AssistEffect" {
            Binding::Assist
        } else {
            Binding::Fire
        };
        let symbol = symbols
            .iter()
            .find(|item| item.kind == RuleKind::Ability && item.name == ability)
            .ok_or_else(|| {
                diagnostic(source, section, line, format!("unknown ability {ability}"))
            })?;
        if !rules.templates()[template]
            .abilities
            .iter()
            .any(|id| id.0 == symbol.id)
        {
            return Err(diagnostic(
                source,
                section,
                line,
                format!("ability {ability} is not mounted"),
            ));
        }
        output.insert((symbol.id, trigger), name.to_ascii_lowercase());
    }
    Ok(output)
}
