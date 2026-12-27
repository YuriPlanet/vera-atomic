// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared, asset-independent launch profiles. All references are resolved at load time.
use super::{animations::Clip, effects::bounded};
use crate::ini::{Fields, IniError, Section, diagnostic, required};
use engine_schema::Symbols;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Spread {
    Axes,
    Radial,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Motion {
    pub spread: Spread,
    pub horizontal: u16,
    pub vertical: [f32; 2],
    pub gravity: f32,
    pub max_fall_speed: Option<u16>,
    pub lift: u16,
    pub ticks: u16,
    pub elasticity: f32,
    pub rest_speed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Voxel {
    Visual(u32),
    Asset(usize),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Image {
    Sheet {
        clip: usize,
        delay: [u16; 2],
    },
    Voxel {
        voxel: Voxel,
        tumble: bool,
        spin_scale: f32,
        scale_percent: u16,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Landing {
    Fade,
    Clip(usize),
    Rest { ticks: u16, template: Option<u32> },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Part {
    pub image: Image,
    pub motion: Motion,
    pub landing: Landing,
    pub trail: Option<(usize, u16)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Catalog {
    voxels: BTreeMap<String, usize>,
    motions: BTreeMap<String, Motion>,
    clips: BTreeMap<String, (usize, u64)>,
    sets: BTreeMap<String, Vec<(String, Part)>>,
    pub choices: Vec<Vec<Part>>,
}

fn motion(source: &str, mut s: Section) -> Result<Motion, IniError> {
    let section = &s.name;
    let fields = &mut s.fields;
    let spread = match required(fields, source, section, s.line, "Spread")?.as_str() {
        "Axes" => Spread::Axes,
        "Radial" => Spread::Radial,
        _ => {
            return Err(diagnostic(
                source,
                section,
                s.line,
                "Spread requires Axes or Radial",
            ));
        }
    };
    let at = fields.get("Vertical").map_or(s.line, |f| f.0);
    let text = required(fields, source, section, s.line, "Vertical")?;
    let bad = || {
        diagnostic(
            source,
            section,
            at,
            "Vertical requires ordered min,max in 0..=600 (whole leptons for Axes)",
        )
    };
    let (min, max) = text.split_once(',').ok_or_else(bad)?;
    let vertical = [min, max].map(|v| v.trim().parse::<f32>().unwrap_or(f32::NAN));
    if vertical[0] > vertical[1]
        || vertical
            .iter()
            .any(|v| !(0.0..=600.0).contains(v) || (spread == Spread::Axes && v.fract() != 0.0))
    {
        return Err(bad());
    }
    let elasticity = bounded(fields, source, section, "Elasticity", 0.0_f32, 0.0..=1.0)?;
    let rest_speed = if elasticity > 0. {
        bounded(fields, source, section, "RestSpeed", 0.0_f32, 0.0..=600.0)?
    } else {
        0.
    };
    let motion = Motion {
        elasticity,
        rest_speed,
        spread,
        vertical,
        max_fall_speed: if fields.contains_key("MaxFallSpeed") {
            Some(bounded(
                fields,
                source,
                section,
                "MaxFallSpeed",
                1,
                1..=600,
            )?)
        } else {
            None
        },
        horizontal: bounded(fields, source, section, "Horizontal", 0, 0..=600)?,
        gravity: bounded(fields, source, section, "Gravity", 0., 0.0..=600.0)?,
        lift: bounded(fields, source, section, "Lift", 0, 0..=600)?,
        ticks: bounded(fields, source, section, "Ticks", 30, 1..=600)?,
    };
    if elasticity > 0. && motion.gravity == 0. {
        return Err(diagnostic(
            source,
            section,
            s.line,
            "Elasticity requires positive Gravity",
        ));
    }
    if let Some((key, (at, _))) = fields.first_key_value() {
        return Err(diagnostic(
            source,
            section,
            *at,
            format!("unknown motion field {key}"),
        ));
    }
    Ok(motion)
}

// Store loose art alongside other non-entity materials. Its ID never enters Rules.
fn voxel(source: &str, mut s: Section, name: &str) -> Result<super::VisualDef, IniError> {
    let fields = &mut s.fields;
    if let Some((key, (at, _))) = fields.iter().find(|(key, _)| {
        !matches!(
            key.as_str(),
            "Image" | "Palette" | "HVA" | "VPL" | "Anchor" | "DepthBias"
        )
    }) {
        return Err(diagnostic(
            source,
            &s.name,
            *at,
            format!("unknown voxel fragment field {key}"),
        ));
    }
    let hva = required(fields, source, &s.name, s.line, "HVA")?;
    let vpl = fields.remove("VPL").map(|(_, s)| s);
    if hva.is_empty() || vpl.as_deref() == Some("") {
        return Err(diagnostic(source, &s.name, s.line, "empty HVA or VPL"));
    }
    fields
        .entry("DepthBias".into())
        .or_insert((s.line, "0".into()));
    let mut def = super::resources::compile(fields, source, &s.name, s.line, name)?;
    def.kind = super::VisualKind::Vxl { hva };
    def.vpl = vpl;
    def.idle.facings = 32;
    def.depth_mode = super::ShpDepthMode::Vertical;
    def.writes_depth = false;
    Ok(def)
}

pub(super) fn compile(
    source: &str,
    sections: Vec<Section>,
    clips: &[Clip],
    art: &mut Vec<super::VisualDef>,
) -> Result<Catalog, IniError> {
    let (motions, sets): (Vec<_>, Vec<_>) = sections
        .into_iter()
        .partition(|s| s.name.starts_with("FragmentMotion:"));
    let mut catalog = Catalog::default();
    if motions.is_empty() && sets.is_empty() {
        return Ok(catalog);
    }
    catalog.clips = clips
        .iter()
        .enumerate()
        .map(|(i, c)| (c.name.clone(), (i, c.max_duration())))
        .collect();
    let name = |s: &Section| {
        s.name
            .split_once(':')
            .map(|(_, v)| v)
            .filter(|v| !v.is_empty() && !v.contains([':', ',']) && v.trim() == *v)
            .map(str::to_owned)
            .ok_or_else(|| diagnostic(source, &s.name, s.line, "invalid fragment name"))
    };
    for s in motions {
        catalog.motions.insert(name(&s)?, motion(source, s)?);
    }
    for s in sets {
        let id = name(&s)?;
        if s.name.starts_with("FragmentVoxel:") {
            catalog.voxels.insert(id.clone(), art.len());
            art.push(voxel(source, s, &id)?);
            continue;
        }
        let err = |at| {
            diagnostic(
                source,
                &s.name,
                at,
                "invalid fragment motion, image, frame delay, landing or trail",
            )
        };
        if s.fields.is_empty() || s.fields.len() > 64 {
            return Err(err(s.line));
        }
        let mut parts = Vec::new();
        let mut fields: Vec<_> = s.fields.into_iter().collect();
        fields.sort_by_key(|(_, (line, _))| *line);
        for (key, (at, value)) in fields {
            let p: Vec<_> = value.split(',').map(str::trim).collect();
            if !matches!(p.len(), 4 | 6) {
                return Err(err(at));
            }
            let ticks = |i: usize| {
                p[i].parse::<u16>()
                    .ok()
                    .filter(|v| (1..=600).contains(v))
                    .ok_or_else(|| err(at))
            };
            let delay = [ticks(1)?, ticks(2)?];
            if delay[0] > delay[1] {
                return Err(err(at));
            }
            let part = Part {
                image: Image::Sheet {
                    clip: catalog.clips.get(&key).ok_or_else(|| err(at))?.0,
                    delay,
                },
                motion: *catalog.motions.get(p[0]).ok_or_else(|| err(at))?,
                landing: catalog.landing(p[3]).ok_or_else(|| err(at))?,
                trail: if p.len() == 6 {
                    Some((catalog.clips.get(p[4]).ok_or_else(|| err(at))?.0, ticks(5)?))
                } else {
                    None
                },
            };
            parts.push((key, part));
        }
        catalog.sets.insert(id, parts);
    }
    Ok(catalog)
}

impl Catalog {
    fn landing(&self, name: &str) -> Option<Landing> {
        if name == "-" {
            return Some(Landing::Fade);
        }
        let &(clip, duration) = self.clips.get(name)?;
        (duration <= 600).then_some(Landing::Clip(clip))
    }

    pub(super) fn bind(
        &mut self,
        fields: &mut Fields,
        source: &str,
        section: &str,
        line: usize,
        symbols: &Symbols,
    ) -> Result<usize, IniError> {
        let err = |at, why| diagnostic(source, section, at, why);
        let items = if let Some((at, name)) = fields.remove("Debris.Set") {
            let set = self
                .sets
                .get(&name)
                .ok_or_else(|| err(at, "unknown Debris.Set"))?;
            let mut items = Vec::new();
            if let Some((at, list)) = fields.remove("Debris.AnimList") {
                for name in list.split(',').map(str::trim) {
                    let part = set
                        .iter()
                        .find(|p| p.0 == name)
                        .ok_or_else(|| err(at, "unknown fragment in Debris.AnimList"))?
                        .1;
                    if items.contains(&part) {
                        return Err(err(at, "duplicate fragment"));
                    }
                    items.push(part);
                }
            } else {
                items.extend(set.iter().map(|p| p.1));
            }
            items
        } else {
            let voxel = if let Some((at, key)) = fields.remove("Debris.Voxel") {
                Voxel::Asset(
                    *self
                        .voxels
                        .get(&key)
                        .ok_or_else(|| err(at, "unknown Debris.Voxel"))?,
                )
            } else {
                let key = required(fields, source, section, line, "Debris.Visual")?;
                Voxel::Visual(
                    symbols
                        .template(&key)
                        .ok_or_else(|| err(line, "unknown Debris.Visual template"))?
                        .0,
                )
            };
            let key = required(fields, source, section, line, "Debris.Motion")?;
            let motion = *self
                .motions
                .get(&key)
                .ok_or_else(|| err(line, "unknown Debris.Motion"))?;
            let tumble = match fields.remove("Debris.Tumble") {
                None => false,
                Some((_, v)) if v == "yes" => true,
                Some((_, v)) if v == "no" => false,
                Some((at, _)) => return Err(err(at, "Debris.Tumble must be yes or no")),
            };
            let spin_scale = bounded(fields, source, section, "Debris.SpinScale", 1.0, 0.0..=8.0)?;
            let scale_percent = bounded(fields, source, section, "Debris.Scale", 100, 1..=400)?;
            let landing = if let Some((at, name)) = fields.remove("Debris.Landing") {
                self.landing(&name)
                    .ok_or_else(|| err(at, "unknown or overlong Debris.Landing"))?
            } else {
                let ticks = bounded(fields, source, section, "Debris.SettleTicks", 0, 0..=600)?;
                if ticks == 0 {
                    Landing::Fade
                } else {
                    let template = fields
                        .remove("Debris.SettleVisual")
                        .map(|(at, name)| {
                            symbols
                                .template(&name)
                                .map(|id| id.0)
                                .ok_or_else(|| err(at, "unknown Debris.SettleVisual"))
                        })
                        .transpose()?;
                    Landing::Rest { ticks, template }
                }
            };
            let trail = fields
                .remove("Debris.Trail")
                .map(|(at, v)| {
                    let bad = || err(at, "Debris.Trail requires clip,interval");
                    let (name, interval) = v.split_once(',').ok_or_else(bad)?;
                    let interval = interval
                        .trim()
                        .parse::<u16>()
                        .ok()
                        .filter(|v| (1..=600).contains(v))
                        .ok_or_else(bad)?;
                    Ok::<_, IniError>((self.clips.get(name.trim()).ok_or_else(bad)?.0, interval))
                })
                .transpose()?;
            vec![Part {
                image: Image::Voxel {
                    voxel,
                    tumble,
                    spin_scale,
                    scale_percent,
                },
                motion,
                landing,
                trail,
            }]
        };
        let index = self.choices.len();
        self.choices.push(items);
        Ok(index)
    }
}
