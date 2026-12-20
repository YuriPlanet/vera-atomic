// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Named client-only beam styles and explicit ability bindings.
use super::effects;
use crate::ini::{Fields, IniError, Section, diagnostic, required};
use engine_render_proto::fx::Point;
use engine_schema::{RuleKind, Rules, Symbols};
use std::collections::BTreeMap;

/// Static XY offset (world leptons) and the independently rotated muzzle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FireMount {
    pub flh: [i32; 3],
    pub origin: [i32; 2],
    pub aim: bool,
}

impl super::VisualConfig {
    pub(crate) fn firing_point(
        &self,
        template: u32,
        ability: u32,
        position: Point,
        facing: u16,
        facing_override: Option<u16>,
    ) -> Option<Point> {
        let def = self.definition(template)?;
        let &FireMount {
            flh: [forward, left, height],
            origin: [x, y],
            ..
        } = def.fire_flh.get(&ability)?;
        let body = f64::from(facing) * std::f64::consts::TAU / 65536.0;
        let pivot = f64::from(def.fire_pivot);
        let angle = f64::from(facing_override.unwrap_or(facing)) * std::f64::consts::TAU / 65_536.0;
        let (sin, cos) = angle.sin_cos();
        let scale = (1_u64 << 24) as f64;
        let dx =
            ((f64::from(x) + pivot * body.cos() + f64::from(forward) * cos + f64::from(left) * sin)
                * scale)
                .round() as i64;
        let dy = ((f64::from(y) + pivot * body.sin() + f64::from(forward) * sin
            - f64::from(left) * cos)
            * scale)
            .round() as i64;
        let dz = i64::from(height) * (1_i64 << 24);
        Some(Point {
            x: position.x.saturating_add(dx),
            y: position.y.saturating_add(dy),
            z: position.z.saturating_add(dz),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BeamKind {
    Electric,
    Laser,
    Radiation,
    Refraction,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BeamStyle {
    pub kind: BeamKind,
    pub follow: bool,
    pub house_color: bool,
    pub tapered: bool,
    pub cycles: u8,
    pub tint: u8,
    pub color: [u8; 3],
    pub core: [u8; 3],
    pub spread: [u8; 3],
    pub strands: u8,
    pub spacing: u16,
    pub displacement: u8,
    pub coupling: u8,
    pub fork: [u8; 3],
    pub delay: u8,
    pub fade: bool,
    /// Pre-scaled light samples. Zero is idle, 1..=64 represent radial masks 0..=63.
    pub contact: [u8; 16],

    pub alternate: Option<(engine_schema::ConditionId, [u8; 3])>,
    pub ticks: u16,
    pub target_height: u16,
    pub target_muzzle: Option<u32>,
    pub supported_width: Option<u8>,
    pub width: u8,
    pub segments: u8,
    pub amplitude: u16,
    pub ground_radius: u8,
    pub ground_ticks: u16,
    pub ground_color: [u8; 3],
    pub ground_opacity: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct StaticBeam {
    pub ends: [[i16; 3]; 2],
    pub style: BeamStyle,
}

pub(super) fn compile(
    source: &str,
    entries: Vec<Section>,
    symbols: &Symbols,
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
            "Refraction" => BeamKind::Refraction,
            _ => {
                return Err(diagnostic(
                    source,
                    section,
                    entry.line,
                    "Kind must be Electric, Laser Radiation or Refraction",
                ));
            }
        };
        let follow = effects::flag(fields, source, section, "FollowSource")?;
        let house_color = effects::flag(fields, source, section, "HouseColor")?;
        if house_color
            && (kind != BeamKind::Laser
                || fields.contains_key("InnerColor")
                || fields.contains_key("OuterColor"))
        {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "HouseColor requires a laser without explicit inner or outer colors",
            ));
        }
        if kind != BeamKind::Refraction
            && ["Tapered", "Cycles", "Tint"]
                .iter()
                .any(|key| fields.contains_key(*key))
        {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "Tapered, Cycles and Tint require Refraction",
            ));
        }
        if kind == BeamKind::Refraction
            && ["Segments", "CoreColor"]
                .iter()
                .any(|key| fields.contains_key(*key))
        {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "Refraction uses Cycles and Color",
            ));
        }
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
        if kind != BeamKind::Electric
            && [
                "Strands",
                "SpacingLeptons",
                "Displacement",
                "Coupling",
                "ForkColor",
                "AlternateColor",
                "AlternateWhen",
            ]
            .iter()
            .any(|k| fields.contains_key(*k))
        {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "electric branch settings require Electric",
            ));
        }
        if kind == BeamKind::Electric
            && (fields.contains_key("Segments") || fields.contains_key("Amplitude"))
        {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "Electric uses SpacingLeptons and Displacement",
            ));
        }
        if fields.contains_key("AlternateWhen") != fields.contains_key("AlternateColor") {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "AlternateWhen and AlternateColor are a pair",
            ));
        }
        let alternate = fields
            .remove("AlternateWhen")
            .map(|(line, name)| {
                let condition = symbols
                    .iter()
                    .find(|s| s.kind == RuleKind::Condition && s.name == name)
                    .ok_or_else(|| {
                        diagnostic(source, section, line, "unknown AlternateWhen condition")
                    })?;
                let color = effects::color(fields, source, section, "AlternateColor", [0; 3])?;
                Ok::<_, IniError>((engine_schema::ConditionId(condition.id), color))
            })
            .transpose()?;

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
        let target_muzzle = fields
            .remove("TargetMuzzle")
            .map(|(line, name)| {
                if fields.contains_key("TargetHeight") {
                    return Err(diagnostic(
                        source,
                        section,
                        line,
                        "TargetMuzzle conflicts with TargetHeight",
                    ));
                }
                symbols
                    .iter()
                    .find(|s| s.kind == RuleKind::Ability && s.name == name)
                    .map(|s| s.id)
                    .ok_or_else(|| {
                        diagnostic(source, section, line, "unknown TargetMuzzle ability")
                    })
            })
            .transpose()?;
        let supported_width = if fields.contains_key("SupportedWidth") {
            if !house_color {
                return Err(diagnostic(
                    source,
                    section,
                    entry.line,
                    "SupportedWidth requires HouseColor",
                ));
            }
            Some(effects::bounded(
                fields,
                source,
                section,
                "SupportedWidth",
                1,
                1..=16,
            )?)
        } else {
            None
        };
        let ticks = effects::bounded(fields, source, section, "Ticks", 12, 1..=600)?;
        let (contact, duration) =
            super::extended::mask_curve(fields, source, section, entry.line)?.unwrap_or_default();
        if duration > ticks {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "Light.Curve exceeds beam lifetime",
            ));
        }
        let style = BeamStyle {
            target_muzzle,
            supported_width,
            target_height: effects::bounded(fields, source, section, "TargetHeight", 0, 0..=4096)?,
            kind,
            follow,
            house_color,
            tapered: effects::flag(fields, source, section, "Tapered")?,
            cycles: effects::bounded(fields, source, section, "Cycles", 3, 1..=32)?,
            tint: effects::bounded(fields, source, section, "Tint", 0, 0..=100)?,
            color,
            core,
            spread,
            strands: effects::bounded(fields, source, section, "Strands", 3, 1..=8)?,
            ticks,
            contact,
            spacing: effects::bounded(fields, source, section, "SpacingLeptons", 64, 8..=1024)?,
            displacement: effects::bounded(fields, source, section, "Displacement", 23, 0..=128)?,
            coupling: effects::bounded(fields, source, section, "Coupling", 102, 0..=255)?,
            fork: effects::color(fields, source, section, "ForkColor", color)?,
            delay: effects::bounded(fields, source, section, "StartDelay", 0, 0..=120)?,
            fade: !fields.contains_key("Fade") || effects::flag(fields, source, section, "Fade")?,

            alternate,
            width: effects::bounded(
                fields,
                source,
                section,
                "Width",
                2,
                1..=if kind == BeamKind::Refraction {
                    128
                } else {
                    16
                },
            )?,
            segments: effects::bounded(fields, source, section, "Segments", 8, 1..=32)?,
            amplitude: effects::bounded(
                fields,
                source,
                section,
                "Amplitude",
                8,
                if kind == BeamKind::Refraction {
                    1..=48
                } else {
                    0..=512
                },
            )?,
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
