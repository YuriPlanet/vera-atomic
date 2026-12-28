// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared, checked light-mask declarations for visible actors and moving particles.
use super::effects;
use crate::ini::{Fields, IniError, Section, diagnostic, number};

use engine_schema::{CounterId, Rules, Symbols, TagId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LightDetail {
    pub combat: bool,
    colored_combat: bool,
    pub flashes: bool,
    pub warhead_particles: bool,
    pub smooth_terrain: bool,
}

impl LightDetail {
    pub(super) fn allows(self, shape: super::LightShape) -> bool {
        match shape {
            super::LightShape::Grid { .. } => true,
            super::LightShape::Mask {
                color: [r, g, b], ..
            } if r != g || g != b => self.colored_combat,
            super::LightShape::Mask { .. } => self.combat,
        }
    }
}

pub(super) fn quality(source: &str, entries: &mut Vec<Section>) -> Result<LightDetail, IniError> {
    let name = "LightDetail";
    let mut fields = entries
        .iter()
        .position(|s| s.name == name)
        .map(|i| entries.remove(i).fields)
        .unwrap_or_default();
    let level = effects::bounded(&mut fields, source, name, "Level", 2u8, 0..=2)?;
    let combat = effects::bounded(&mut fields, source, name, "CombatMinimum", 0u8, 0..=2)?;
    let flash = effects::bounded(&mut fields, source, name, "FlashMinimum", 0u8, 0..=2)?;
    let check_colored = effects::flag(&mut fields, source, name, "CombatMinimum.ApplyColored")?;
    let hide = effects::flag(&mut fields, source, name, "HideFlashes")?;
    let smooth_terrain = effects::flag(&mut fields, source, name, "SmoothTerrain")?;
    let warhead_particles = effects::flag(&mut fields, source, name, "WarheadParticles")?;
    if let Some((key, (line, _))) = fields.into_iter().next() {
        return Err(diagnostic(source, name, line, format!("unknown {key}")));
    }
    Ok(LightDetail {
        smooth_terrain,
        combat: !hide && level >= combat,
        colored_combat: !hide && (!check_colored || level >= combat),
        flashes: !hide && level >= flash,
        warhead_particles,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Mask {
    Indexed { name: String, optional: bool },
    Spot(u8),
}

impl Mask {
    pub(super) fn parse(
        fields: &mut Fields,
        source: &str,
        section: &str,
        key: &str,
    ) -> Result<Option<Self>, IniError> {
        if let Some((line, name)) = fields.remove(key) {
            if name.len() <= 4 || !name.to_ascii_lowercase().ends_with(".shp") {
                return Err(diagnostic(
                    source,
                    section,
                    line,
                    format!("{key} requires an indexed .shp mask"),
                ));
            }
            let optional = effects::flag(fields, source, section, "Optional")?;
            return Ok(Some(Self::Indexed {
                name: name.to_ascii_lowercase(),
                optional,
            }));
        }
        if fields.contains_key("SpotSize") {
            return effects::bounded(fields, source, section, "SpotSize", 0, 1..=89)
                .map(Self::Spot)
                .map(Some);
        }
        Ok(None)
    }
}

impl super::VisualConfig {
    pub(in crate::visuals) fn mask_files(&self) -> impl Iterator<Item = (&String, bool)> {
        let particles = self
            .emitters
            .iter()
            .flatten()
            .filter_map(|e| e.motion.as_ref()?.mask.as_ref());
        self.alpha_images
            .values()
            .map(|a| &a.mask)
            .chain(particles)
            .filter_map(|m| match m {
                Mask::Indexed { name, optional } => Some((name, *optional)),
                Mask::Spot(_) => None,
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Projection {
    /// Leptons on the horizontal plane, before sampling the receiver.
    pub distance: u16,
    /// Arc width in radians, angular speed and acceleration per display tick.
    pub sweep: Option<[f32; 3]>,
}

fn projection(fields: &mut Fields, src: &str, sec: &str) -> Result<Option<Projection>, IniError> {
    if !fields.contains_key("ProjectDistance") {
        return Ok(None);
    }
    let distance = effects::bounded(fields, src, sec, "ProjectDistance", 0u16, 0..=8192)?;
    let sweep = fields.remove("Sweep").map(|(at, value)| {
        let parse = || {
            let mut parts = value.split(',').map(|s| s.trim().parse::<f32>());
            let width = parts.next()?.ok()?;
            let rate = parts.next()?.ok()?;
            let accel = parts.next()?.ok()?;
            (distance != 0 && parts.next().is_none()
                && (0.001..=std::f32::consts::TAU).contains(&width)
                && (0.0001..=width).contains(&rate)
                && (0.000001..=rate).contains(&accel))
                .then_some([width,rate,accel])
        };
        parse().ok_or_else(||diagnostic(src, sec, at, "Sweep requires a positive projection distance and arc,speed,acceleration in radians per tick"))
    }).transpose()?;
    Ok(Some(Projection { distance, sweep }))
}

/// Palette-independent masks can follow a template without replacing its artwork.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AlphaImage {
    pub mask: Mask,
    pub projection: Option<Projection>,
    pub turret: bool,
    pub offset: [i16; 2],
    pub facing_offset: u16,
    pub excluded: Option<TagId>,
    pub power: Option<(CounterId, CounterId, bool)>,
}

pub(super) fn alpha_image(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    rules: &Rules,
    symbols: &Symbols,
) -> Result<AlphaImage, IniError> {
    let mask = Mask::parse(fields, source, section, "Image")?.ok_or_else(|| {
        diagnostic(
            source,
            section,
            line,
            "AlphaImage requires Image or SpotSize",
        )
    })?;
    let turret = match fields.remove("Facing") {
        None => false,
        Some((_, v)) if v == "Body" => false,
        Some((_, v)) if v == "Turret" => true,
        Some((at, _)) => {
            return Err(diagnostic(
                source,
                section,
                at,
                "Facing requires Body or Turret",
            ));
        }
    };
    let excluded = fields
        .remove("When.NotTag")
        .map(|(at, name)| {
            symbols
                .tag(&name)
                .ok_or_else(|| diagnostic(source, section, at, "unknown When.NotTag"))
        })
        .transpose()?;
    Ok(AlphaImage {
        mask,
        turret,
        projection: projection(fields, source, section)?,
        offset: [
            number(fields, source, section, "OffsetX", 0)?,
            number(fields, source, section, "OffsetY", 0)?,
        ],
        facing_offset: number(fields, source, section, "FacingOffset", 0)?,
        excluded,
        power: super::building::comparison(fields, source, section, line, rules, symbols, "When")?,
    })
}
