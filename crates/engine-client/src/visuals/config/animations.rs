// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Atomic-authored SHP animation clips and typed cue bindings.
use super::{VisualDef, resources};
use crate::ini::{self, IniError, diagnostic as error, number, required};
use engine_schema::{RuleKind, Rules, Symbols};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Normal,
    Flat,
    Tiled,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Clip {
    pub name: String,
    pub visual: VisualDef,
    pub ticks: u16,
    pub opacity: u8,
    pub opacity_steps: bool,
    pub mode: Mode,
    pub tiles: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Trigger {
    WeaponFired,
    ProjectileArrived,
    DamageApplied,
    EntityDestroyed,
    Attached,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Binding {
    pub trigger: Trigger,
    pub subject: u32,
    pub warhead: Option<u32>,
    pub by_facing: bool,
    pub clips: Vec<usize>,
    pub follow: bool,
    pub footprint: Vec<(i32, i32)>,
    pub delay: u16,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Animations {
    pub clips: Vec<Clip>,
    pub bindings: Vec<Binding>,
    pub by_key: BTreeMap<(Trigger, u32), Vec<usize>>,
}

fn unknown(source: &str, section: &ini::Section) -> Result<(), IniError> {
    if let Some((key, (line, _))) = section.fields.iter().min_by_key(|(_, (line, _))| *line) {
        return Err(error(
            source,
            &section.name,
            *line,
            format!("unknown field {key}"),
        ));
    }
    Ok(())
}

pub(super) fn compile(
    source: &str,
    sections: Vec<ini::Section>,
    rules: &Rules,
    symbols: &Symbols,
) -> Result<Animations, IniError> {
    let mut result = Animations::default();
    let mut names = BTreeMap::new();
    let (clips, bindings): (Vec<_>, Vec<_>) = sections
        .into_iter()
        .partition(|s| s.name.starts_with("Animation:"));
    if clips.len() > 256 || bindings.len() > 512 {
        return Err(error(
            source,
            "",
            0,
            "animation configuration exceeds limit",
        ));
    }
    for mut section in clips {
        let name = section
            .name
            .strip_prefix("Animation:")
            .unwrap_or_default()
            .to_owned();
        if name.is_empty() || name.contains(':') {
            return Err(error(
                source,
                &section.name,
                section.line,
                "invalid animation name",
            ));
        }
        let mode = match section
            .fields
            .remove("Mode")
            .map(|(_, value)| value)
            .as_deref()
            .unwrap_or("Normal")
        {
            "Normal" => Mode::Normal,
            "Flat" => Mode::Flat,
            "Tiled" => Mode::Tiled,
            _ => {
                return Err(error(
                    source,
                    &section.name,
                    section.line,
                    "Mode must be Normal, Flat or Tiled",
                ));
            }
        };
        for key in ["DepthBias", "DepthMode"] {
            if let Some((line, _)) = section.fields.get(key) {
                return Err(error(
                    source,
                    &section.name,
                    *line,
                    format!(
                        "use {} instead of {key}",
                        if key == "DepthBias" {
                            "ZAdjust"
                        } else {
                            "Mode"
                        }
                    ),
                ));
            }
        }
        if mode != Mode::Tiled
            && let Some((line, _)) = section.fields.get("Tiles")
        {
            return Err(error(
                source,
                &section.name,
                *line,
                "Tiles requires Mode=Tiled",
            ));
        }
        let ticks: u16 = number(
            &mut section.fields,
            source,
            &section.name,
            "TicksPerFrame",
            1,
        )?;
        let opacity: u8 = number(&mut section.fields, source, &section.name, "Opacity", 100)?;
        let opacity_steps = match section.fields.remove("OpacityFade") {
            None => false,
            Some((_, value)) if value == "Steps" => true,
            Some((line, _)) => {
                return Err(error(
                    source,
                    &section.name,
                    line,
                    "OpacityFade must be Steps",
                ));
            }
        };
        let tiles: u8 = number(&mut section.fields, source, &section.name, "Tiles", 16)?;
        let y_sort: i32 = number(&mut section.fields, source, &section.name, "YSortAdjust", 0)?;
        let z: i32 = number(&mut section.fields, source, &section.name, "ZAdjust", 0)?;
        if ticks == 0
            || ticks > 600
            || ![25, 50, 75, 100].contains(&opacity)
            || tiles == 0
            || tiles > 64
            || y_sort.unsigned_abs() > 8192
            || z.unsigned_abs() > 8192
        {
            return Err(error(
                source,
                &section.name,
                section.line,
                "animation timing, opacity or offset outside supported range",
            ));
        }
        // Sprite local depth grows toward the viewer; authored negative ZAdjust
        // is the familiar convention for bringing an animation forward.
        section
            .fields
            .insert("DepthBias".into(), (section.line, (-z).to_string()));
        section.fields.insert(
            "DepthMode".into(),
            (
                section.line,
                if mode == Mode::Flat {
                    "Flat"
                } else {
                    "Vertical"
                }
                .into(),
            ),
        );
        let mut visual = resources::compile(
            &mut section.fields,
            source,
            &section.name,
            section.line,
            &name,
        )?;
        visual.y_sort = y_sort;
        if mode != Mode::Normal && visual.shadow {
            return Err(error(
                source,
                &section.name,
                section.line,
                "Flat and Tiled animations cannot declare Shadow=yes",
            ));
        }
        unknown(source, &section)?;
        names.insert(name.clone(), result.clips.len());
        result.clips.push(Clip {
            name,
            visual,
            ticks,
            opacity,
            opacity_steps,
            mode,
            tiles,
        });
    }
    for mut section in bindings {
        let name = section
            .name
            .strip_prefix("AnimationBinding:")
            .unwrap_or_default();
        if name.is_empty() || name.contains(':') {
            return Err(error(
                source,
                &section.name,
                section.line,
                "invalid animation binding name",
            ));
        }
        let trigger = match required(
            &mut section.fields,
            source,
            &section.name,
            section.line,
            "Trigger",
        )?
        .as_str()
        {
            "WeaponFired" => Trigger::WeaponFired,
            "ProjectileArrived" => Trigger::ProjectileArrived,
            "DamageApplied" => Trigger::DamageApplied,
            "EntityDestroyed" => Trigger::EntityDestroyed,
            "Attached" => Trigger::Attached,
            _ => {
                return Err(error(
                    source,
                    &section.name,
                    section.line,
                    "unknown animation trigger",
                ));
            }
        };
        let subject = required(
            &mut section.fields,
            source,
            &section.name,
            section.line,
            "Subject",
        )?;
        let kind = if trigger == Trigger::WeaponFired {
            RuleKind::Ability
        } else {
            RuleKind::Entity
        };
        let subject = symbols
            .iter()
            .find(|s| s.kind == kind && s.name == subject)
            .map(|s| s.id)
            .ok_or_else(|| {
                error(
                    source,
                    &section.name,
                    section.line,
                    "unknown animation subject",
                )
            })?;
        let warhead = section
            .fields
            .remove("Warhead")
            .map(|(line, value)| {
                if trigger != Trigger::EntityDestroyed {
                    return Err(error(
                        source,
                        &section.name,
                        line,
                        "Warhead requires EntityDestroyed",
                    ));
                }
                symbols
                    .iter()
                    .find(|s| s.kind == RuleKind::Warhead && s.name == value)
                    .map(|s| s.id)
                    .ok_or_else(|| error(source, &section.name, line, "unknown warhead"))
            })
            .transpose()?;
        let clip_names = required(
            &mut section.fields,
            source,
            &section.name,
            section.line,
            "AnimList",
        )?;
        let clips = clip_names
            .split(',')
            .map(|name| {
                names.get(name.trim()).copied().ok_or_else(|| {
                    error(
                        source,
                        &section.name,
                        section.line,
                        format!("unknown animation {}", name.trim()),
                    )
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        if clips.is_empty() || clips.len() > 64 {
            return Err(error(
                source,
                &section.name,
                section.line,
                "AnimList requires 1..64 names",
            ));
        }
        let by_facing = match section.fields.remove("Selection") {
            None => false,
            Some((_, s))
                if s == "Facing" && trigger == Trigger::WeaponFired && clips.len() == 8 =>
            {
                true
            }
            Some((at, _)) => {
                return Err(error(
                    source,
                    &section.name,
                    at,
                    "Selection=Facing requires WeaponFired and eight clockwise clips from north",
                ));
            }
        };
        let follow = match section.fields.remove("Follow") {
            None => false,
            Some((line, value)) => {
                if trigger != Trigger::WeaponFired {
                    return Err(error(
                        source,
                        &section.name,
                        line,
                        "Follow requires WeaponFired",
                    ));
                }
                match value.as_str() {
                    "yes" => true,
                    "no" => false,
                    _ => {
                        return Err(error(
                            source,
                            &section.name,
                            line,
                            "Follow must be yes or no",
                        ));
                    }
                }
            }
        };
        let footprint = match section
            .fields
            .remove("Footprint")
            .map(|(_, v)| v)
            .as_deref()
            .unwrap_or("no")
        {
            "yes" if trigger == Trigger::EntityDestroyed => rules.templates()[subject as usize]
                .footprint
                .iter()
                .map(|p| (p.0, p.1))
                .collect(),
            "no" => Vec::new(),
            _ => {
                return Err(error(
                    source,
                    &section.name,
                    section.line,
                    "Footprint requires EntityDestroyed and yes or no",
                ));
            }
        };
        if footprint.is_empty()
            && let Some((line, _)) = section.fields.get("DelayStep")
        {
            return Err(error(
                source,
                &section.name,
                *line,
                "DelayStep requires Footprint=yes",
            ));
        }
        let delay: u16 = number(&mut section.fields, source, &section.name, "DelayStep", 0)?;
        if delay > 600 {
            return Err(error(
                source,
                &section.name,
                section.line,
                "DelayStep exceeds 600",
            ));
        }
        unknown(source, &section)?;
        result
            .by_key
            .entry((trigger, subject))
            .or_default()
            .push(result.bindings.len());
        result.bindings.push(Binding {
            trigger,
            subject,
            warhead,
            by_facing,
            clips,
            follow,
            footprint,
            delay,
        });
    }
    Ok(result)
}
