// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Atomic-authored SHP animation clips and typed cue bindings.
mod attached;
mod hit;
mod opacity;
mod sampling;
mod subjects;
mod trail;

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
    pub palette_fallback: Option<String>,
    pub smudge: Option<super::smudge::ClipMark>,
    ticks: u16,
    ticks_by_rate: Option<[u16; 6]>,
    loop_start: u32,
    loop_end: u32,
    repeats: u16,
    reverse: bool,
    run: Option<Run>,
    pub opacity: u8,
    opacity_at: Box<[(u32, u8)]>,
    pub mode: Mode,
    pub tiles: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Trigger {
    WeaponFired,
    ProjectileLaunched,
    ProjectileArrived,
    DamageApplied,
    EntityDestroyed,
    Attached,
    FlightTrail,
    TagEntered,
    Notice,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Binding {
    pub trigger: Trigger,
    pub contact_land: Option<engine_schema::LandTypeMask>,
    pub status: Option<engine_schema::StatusId>,
    pub rows: Option<attached::Rows>,
    pub pulse: Option<attached::Pulse>,
    pub warhead: Option<u32>,
    pub hit: hit::HitPattern,
    pub replaces_body: bool,
    pub by_facing: bool,
    origin: subjects::Origin,
    pub clips: Vec<usize>,
    pub flash_ticks: u16,
    pub follow: bool,
    pub trail: Option<trail::Trail>,
    pub footprint: Vec<(i32, i32)>,
    pub delay: u16,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Animations {
    pub fragments: super::fragments::Catalog,
    pub clips: Vec<Clip>,
    pub bindings: Vec<Binding>,
    pub watched_tags: Vec<u32>,
    pub attached_status: BTreeMap<engine_schema::StatusId, Vec<usize>>,
    pub by_damage_warhead: BTreeMap<u32, Vec<usize>>,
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
    deaths: Vec<ini::Section>,
    rules: &Rules,
    symbols: &Symbols,
) -> Result<Animations, IniError> {
    let mut result = Animations::default();
    let mut names = BTreeMap::new();
    let (clips, bindings): (Vec<_>, Vec<_>) = sections
        .into_iter()
        .partition(|s| s.name.starts_with("Animation:"));
    // Clip images and keyed cue references have separate budgets. Per-warhead
    // death replacements reuse clips and are indexed by subject, never scanned globally.
    if clips.len() > 256 || bindings.len() + deaths.len() > 2048 {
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
        let ticks_by_rate =
            frame_delays(&mut section.fields, source, &section.name, "TicksByRate")?;
        if ticks_by_rate.is_some_and(|rates| {
            rates.iter().any(|&n| n > 600) || section.fields.contains_key("TicksPerFrame")
        }) {
            return Err(error(
                source,
                &section.name,
                section.line,
                "TicksByRate replaces TicksPerFrame and must use delays in 1..=600",
            ));
        }
        let ticks: u16 = number(
            &mut section.fields,
            source,
            &section.name,
            "TicksPerFrame",
            ticks_by_rate.map_or(1, |rates| rates[2]),
        )?;
        let opacity: u8 = number(&mut section.fields, source, &section.name, "Opacity", 100)?;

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
                    // A decal follows the receiver's screen-row gradient.
                    // A constant Z plane cuts through the terrain at its anchor.
                    "Ground"
                } else {
                    "Upright"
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
        let opacity_at = opacity::parse(
            &mut section.fields,
            source,
            &section.name,
            visual.idle.frames,
        )?;
        let (remap, style) =
            super::palette::compile(&mut section.fields, source, &section.name, false)?;
        if remap != super::Remap::None {
            return Err(error(
                source,
                &section.name,
                section.line,
                "independent clips have no house for Remap",
            ));
        }
        visual.display_layer = super::display::parse(&mut section.fields, source, &section.name)?;
        visual.palette_style = style;
        visual.y_sort = y_sort;
        // Transient clips test against scenery but never become opaque scenery.
        // Equal-position impact art then follows its victim in painter order.
        visual.writes_depth = false;
        if mode != Mode::Normal && visual.shadow {
            return Err(error(
                source,
                &section.name,
                section.line,
                "Flat and Tiled animations cannot declare Shadow=yes",
            ));
        }
        let loop_start = number(
            &mut section.fields,
            source,
            &section.name,
            "LoopStart",
            0u32,
        )?;
        let loop_end = number(
            &mut section.fields,
            source,
            &section.name,
            "LoopEnd",
            visual.idle.frames,
        )?;
        let repeats = number(
            &mut section.fields,
            source,
            &section.name,
            "LoopCount",
            1u16,
        )?;
        let reverse = match section.fields.remove("Playback") {
            None => false,
            Some((_, s)) if s == "Reverse" => true,
            Some((line, _)) => return Err(error(source, &section.name, line, "expected Reverse")),
        };
        if loop_start >= loop_end || loop_end > visual.idle.frames || !(1..=256).contains(&repeats)
        {
            return Err(error(
                source,
                &section.name,
                section.line,
                "invalid animation loop interval or count",
            ));
        }
        let run = Run::read(
            source,
            &mut section,
            visual.idle.frames,
            reverse || repeats != 1,
        )?;
        let palette_fallback = section
            .fields
            .remove("PaletteFallback")
            .map(|(at, name)| {
                if !name.to_ascii_lowercase().ends_with(".pal")
                    || name.len() <= 4
                    || name.eq_ignore_ascii_case(&visual.palette)
                {
                    return Err(error(
                        source,
                        &section.name,
                        at,
                        "PaletteFallback requires a distinct palette file",
                    ));
                }
                Ok(name)
            })
            .transpose()?;
        let smudge = super::smudge::clip(source, &mut section, visual.idle.frames, run.is_some())?;
        unknown(source, &section)?;
        names.insert(name.clone(), result.clips.len());
        result.clips.push(Clip {
            name,
            palette_fallback,
            smudge,
            visual,
            ticks,
            ticks_by_rate,
            loop_start,
            loop_end,
            repeats,
            reverse,
            run,
            opacity,
            opacity_at,
            mode,
            tiles,
        });
    }
    for (mut section, replaces_body) in bindings
        .into_iter()
        .map(|s| (s, false))
        .chain(deaths.into_iter().map(|s| (s, true)))
    {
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
            "ProjectileLaunched" => Trigger::ProjectileLaunched,
            "ProjectileArrived" => Trigger::ProjectileArrived,
            "DamageApplied" => Trigger::DamageApplied,
            "EntityDestroyed" => Trigger::EntityDestroyed,
            "Attached" => Trigger::Attached,
            "FlightTrail" => Trigger::FlightTrail,
            "TagEntered" => Trigger::TagEntered,
            "Notice" => Trigger::Notice,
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
        let kind = trigger.subject_kind();
        let mut subjects = subject.split(',');
        let first = subjects.next().unwrap().trim();
        let subject =
            if first == "*" && matches!(trigger, Trigger::DamageApplied | Trigger::Attached) {
                None
            } else {
                Some(
                    symbols
                        .iter()
                        .find(|s| s.kind == kind && s.name == first)
                        .ok_or_else(|| {
                            error(
                                source,
                                &section.name,
                                section.line,
                                "unknown animation subject",
                            )
                        })?
                        .id,
                )
            };
        let warhead = section
            .fields
            .remove("Warhead")
            .map(|(line, value)| {
                if !matches!(trigger, Trigger::EntityDestroyed | Trigger::DamageApplied) {
                    return Err(error(
                        source,
                        &section.name,
                        line,
                        "Warhead requires DamageApplied or EntityDestroyed",
                    ));
                }
                symbols
                    .iter()
                    .find(|s| s.kind == RuleKind::Warhead && s.name == value)
                    .map(|s| s.id)
                    .ok_or_else(|| error(source, &section.name, line, "unknown warhead"))
            })
            .transpose()?;
        let flash_ticks = if trigger == Trigger::TagEntered {
            super::effects::bounded(
                &mut section.fields,
                source,
                &section.name,
                "FlashTicks",
                0,
                0..=3600,
            )?
        } else {
            0
        };
        // A tag edge can change an existing body's light without allocating a clip.
        let clip_names = if flash_ticks > 0 && !section.fields.contains_key("AnimList") {
            None
        } else {
            Some(required(
                &mut section.fields,
                source,
                &section.name,
                section.line,
                "AnimList",
            )?)
        };
        let clips = clip_names
            .as_deref()
            .into_iter()
            .flat_map(|list| list.split(','))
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
        if clips.len() > 64 {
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
                if !matches!(
                    trigger,
                    Trigger::WeaponFired | Trigger::DamageApplied | Trigger::TagEntered
                ) {
                    return Err(error(
                        source,
                        &section.name,
                        line,
                        "Follow requires WeaponFired, DamageApplied or TagEntered",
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
        if follow && clips.is_empty() {
            return Err(error(
                source,
                &section.name,
                section.line,
                "Follow=yes requires AnimList",
            ));
        }
        let origin =
            subjects::Origin::read(source, &mut section, symbols, trigger, follow, by_facing)?;
        let footprint = match section
            .fields
            .remove("Footprint")
            .map(|(_, v)| v)
            .as_deref()
            .unwrap_or("no")
        {
            "yes" if matches!(trigger, Trigger::EntityDestroyed | Trigger::DamageApplied) => rules
                .templates()[subject.ok_or_else(|| {
                error(
                    source,
                    &section.name,
                    section.line,
                    "Footprint requires a named entity",
                )
            })? as usize]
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
                    "Footprint requires DamageApplied or EntityDestroyed and yes or no",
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
        let trail = if trigger == Trigger::FlightTrail {
            Some(trail::Trail::read(&mut section, source, rules, subject)?)
        } else {
            None
        };
        let (status, rows) = if trigger == Trigger::Attached {
            let gate = super::state_tint::status_gate(
                &mut section.fields,
                source,
                &section.name,
                symbols,
            )?;
            (
                gate,
                attached::Rows::read(&mut section, source, &clips, &result.clips)?,
            )
        } else {
            (None, None)
        };
        let pulse = if trigger == Trigger::Attached {
            attached::Pulse::read(&mut section, source, rows.is_some())?
        } else {
            None
        };
        let hit = hit::HitPattern::read(trigger, &mut section, source)?;
        let contact_land = if trigger == Trigger::ProjectileArrived {
            section
                .fields
                .remove("ContactLand")
                .map(|(at, s)| {
                    s.parse()
                        .map_err(|reason: String| error(source, &section.name, at, &reason))
                })
                .transpose()?
        } else {
            None
        };
        unknown(source, &section)?;
        if trigger == Trigger::Attached && subject.is_none() {
            let gate = status
                .filter(|_| subjects.next().is_none())
                .ok_or_else(|| {
                    error(
                        source,
                        &section.name,
                        section.line,
                        "Attached Subject=* requires When.Status and no other subject",
                    )
                })?;
            result
                .attached_status
                .entry(gate)
                .or_default()
                .push(result.bindings.len());
        } else {
            result.bind_subjects(
                source, &section, symbols, trigger, subject, subjects, warhead,
            )?;
        }
        result.bindings.push(Binding {
            trigger,
            contact_land,
            status,
            rows,
            pulse,
            warhead,
            hit,
            replaces_body,
            by_facing,
            origin,
            clips,
            flash_ticks,
            follow,
            trail,
            footprint,
            delay,
        });
    }
    Ok(result)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    frames: u32,
    elapsed: u64,
    speed: u16,
    tail: u32,
    ticks: u16,
}
// Lower per-visual substitutions through the ordinary checked cue compiler.
pub(super) fn death_clips(
    source: &str,
    sections: &mut [ini::Section],
) -> Result<Vec<ini::Section>, IniError> {
    let mut extra = Vec::new();
    for s in sections.iter_mut() {
        let Some(host) = s.name.strip_prefix("Visual:") else {
            continue;
        };
        for key in s
            .fields
            .keys()
            .filter(|k| k.starts_with("DeathWarhead."))
            .cloned()
            .collect::<Vec<_>>()
        {
            let (line, value) = &s.fields[&key];
            let Some(name) = value
                .strip_prefix("Animation(")
                .and_then(|n| n.strip_suffix(')'))
            else {
                continue;
            };
            if name.contains(',')
                || name.is_empty()
                || s.fields.get("Kind").is_none_or(|(_, v)| v != "SHP")
            {
                return Err(error(
                    source,
                    &s.name,
                    *line,
                    "death substitution requires one clip on a SHP visual",
                ));
            }
            let fields = [
                ("Trigger", "EntityDestroyed"),
                ("Subject", host),
                ("Warhead", &key["DeathWarhead.".len()..]),
                ("AnimList", name),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), (*line, v.to_owned())))
            .collect();
            extra.push(ini::Section {
                name: format!("AnimationBinding:{host}.{key}"),
                line: *line,
                fields,
            });
            s.fields.remove(&key);
        }
    }
    Ok(extra)
}
impl Animations {
    #[cfg(feature = "window")]
    pub(crate) fn directional_flash(&self, ability: u32) -> bool {
        self.by_key
            .get(&(Trigger::WeaponFired, ability))
            .is_some_and(|ids| ids.iter().any(|&id| self.bindings[id].by_facing))
    }

    #[cfg(feature = "window")]
    pub(crate) fn death_replacement(&self, template: u32, warhead: Option<u32>) -> Option<usize> {
        let target = warhead?;
        self.by_key
            .get(&(Trigger::EntityDestroyed, template))?
            .iter()
            .copied()
            .find(|&i| {
                let b = &self.bindings[i];
                b.replaces_body && b.warhead == Some(target)
            })
    }
}

pub(super) fn frame_delays(
    fields: &mut ini::Fields,
    source: &str,
    section: &str,
    key: &str,
) -> Result<Option<[u16; 6]>, IniError> {
    fields
        .remove(key)
        .map(|(at, text)| {
            let invalid = || {
                error(
                    source,
                    section,
                    at,
                    format!("{key} requires six positive frame delays"),
                )
            };
            let values = text
                .split(',')
                .map(|v| v.trim().parse::<u16>())
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| invalid())?;
            if values.contains(&0) {
                return Err(invalid());
            }
            values.try_into().map_err(|_| invalid())
        })
        .transpose()
}
