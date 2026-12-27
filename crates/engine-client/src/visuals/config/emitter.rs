// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Continuous emitters and one-shot bursts share the same particle motion.
use super::animations::Clip;
use super::{
    alpha::{LightDetail, Mask},
    effects,
};
use crate::ini::{Fields, IniError, Section, diagnostic, required};
use engine_schema::{Rules, Symbols, TagId};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ParticleMotion {
    pub mask: Option<Mask>,
    pub animation: Option<usize>,
    pub repeat: bool,
    pub tail: Option<(usize, [u16; 2])>,
    /// Max planar drift, ticks per step, one change per N steps on average.
    pub drift: Option<[u16; 3]>,
    pub above_surface: Option<i16>,
    pub wind: [i16; 3],
    pub gravity: i16,
    /// Hundredths of a lepton/tick², opposing the current velocity.
    pub deceleration: u16,
    pub drag: u16,
    pub scatter: [u16; 3],
    pub radius: u16,
    pub bounces: u8,
    pub restitution: u8,
    pub child: Option<(usize, u16)>,
    pub impact: Option<usize>,
    pub colors: Vec<[u8; 3]>,
    pub color_rate: u8,
    pub size: u8,
    pub lift: i16,
}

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

/// Sample a span at equal lepton intervals, optionally with a helical offset.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Span {
    pub spacing: u16,
    pub radius: u16,
    pub twist: i16,
    pub spread: u16,
    pub out_speed: i16,
    pub out_scatter: u16,
    pub heading_scatter: u16,
}

impl Span {
    fn parse(
        f: &mut Fields,
        src: &str,
        sec: &str,
        line: usize,
        mode: EmitterMode,
    ) -> Result<Option<Self>, IniError> {
        if !f.contains_key("Spacing") {
            return Ok(None);
        }
        if mode != EmitterMode::Aim || f.contains_key("Count") || f.contains_key("MinCount") {
            return Err(diagnostic(
                src,
                sec,
                line,
                "Spacing replaces Count and requires Aim",
            ));
        }
        let spacing = effects::bounded(f, src, sec, "Spacing", 1, 1..=4096)?;
        let radius = effects::bounded(f, src, sec, "SpiralRadius", 0, 0..=4096)?;
        let twist = effects::bounded(f, src, sec, "Twist", 0, -3142..=3142)?;
        let spread = effects::bounded(f, src, sec, "Spread", 0, 0..=4096)?;
        let out_speed = effects::bounded(f, src, sec, "RadialSpeed", 0, -25600..=25600)?;
        let out_scatter = effects::bounded(f, src, sec, "RadialScatter", 0, 0..=25600)?;
        let heading_scatter = effects::bounded(f, src, sec, "DirectionScatter", 0, 0..=1000)?;
        if (twist == 0) != (radius == 0)
            || out_speed == 0 && (out_scatter > 0 || heading_scatter > 0)
        {
            return Err(diagnostic(
                src,
                sec,
                line,
                "SpiralRadius and Twist must be paired; radial scatter needs RadialSpeed",
            ));
        }
        Ok(Some(Self {
            spacing,
            radius,
            twist,
            spread,
            out_speed,
            out_scatter,
            heading_scatter,
        }))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Trigger {
    Periodic,
    Beam(String),
    Death { warhead: u32, delay: u16 },
}

impl EmitterStyle {
    pub(crate) fn periodic(&self) -> bool {
        matches!(self.trigger, Trigger::Periodic)
    }
    pub(crate) fn beam(&self) -> Option<&str> {
        match &self.trigger {
            Trigger::Beam(name) => Some(name),
            _ => None,
        }
    }
    #[cfg(feature = "window")]
    pub(crate) fn death_delay(&self, hit: u32) -> Option<u16> {
        match self.trigger {
            Trigger::Death { warhead, delay } if warhead == hit => Some(delay),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EmitterStyle {
    pub name: String,
    pub mode: EmitterMode,
    trigger: Trigger,
    pub(crate) span: Option<Span>,
    pub min_count: u8,
    pub tag: Option<TagId>,
    pub health_below: Option<u8>,
    pub health_at_most: Option<u8>,
    pub health_at_least: Option<u8>,
    pub(crate) variant: Option<(u8, u8, u8)>,
    pub chance: u8,
    pub limit: u16,
    pub(crate) motion: Option<Arc<ParticleMotion>>,
    pub period: u16,
    pub count: u8,
    pub lifetime: u16,
    pub lifetime_max: u16,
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

pub(super) fn vector<T: std::str::FromStr, const N: usize>(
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
    clips: &[Clip],
    detail: LightDetail,
) -> Result<Vec<Vec<EmitterStyle>>, IniError> {
    let mut result = vec![Vec::new(); rules.templates().len()];
    let mut groups = BTreeMap::new();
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
        let trigger = match (fields.remove("OnBeam"), fields.remove("OnDeathWarhead")) {
            (None, None) => Trigger::Periodic,
            (Some((_, name)), None) if !name.is_empty() => Trigger::Beam(name.to_ascii_lowercase()),
            (None, Some((at, name))) if mode == EmitterMode::Point => {
                let warhead = symbols
                    .iter()
                    .find(|s| s.kind == engine_schema::RuleKind::Warhead && s.name == name)
                    .ok_or_else(|| diagnostic(source, section, at, "unknown OnDeathWarhead"))?
                    .id;
                let delay = effects::bounded(fields, source, section, "Delay", 0, 0..=600)?;
                Trigger::Death { warhead, delay }
            }
            _ => {
                return Err(diagnostic(
                    source,
                    section,
                    entry.line,
                    "choose one beam or point death trigger",
                ));
            }
        };
        let periodic = matches!(trigger, Trigger::Periodic);
        if !periodic
            && [
                "Period",
                "Limit",
                "VariantGroup",
                "Tag",
                "HealthBelow",
                "HealthAtMost",
                "HealthAtLeast",
                "OffsetFacing",
            ]
            .iter()
            .any(|key| fields.contains_key(*key))
        {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "bursts cannot have periodic or host-state fields",
            ));
        }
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
        let health_at_most = fields
            .contains_key("HealthAtMost")
            .then(|| effects::bounded(fields, source, section, "HealthAtMost", 0u8, 0..=100))
            .transpose()?;
        if health_at_most.is_some() && health_below.is_some() {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "HealthAtMost replaces HealthBelow",
            ));
        }
        let health_at_least = fields
            .contains_key("HealthAtLeast")
            .then(|| effects::bounded(fields, source, section, "HealthAtLeast", 0u8, 0..=100))
            .transpose()?;
        if health_at_least
            .zip(health_at_most)
            .is_some_and(|(a, b)| a > b)
            || health_at_least
                .zip(health_below)
                .is_some_and(|(a, b)| a >= b)
        {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "empty emitter health range",
            ));
        }
        let chance = effects::bounded(fields, source, section, "Chance", 100, 1..=100)?;
        let limit = effects::bounded(fields, source, section, "Limit", 2048, 1..=2048)?;
        let group = fields
            .remove("VariantGroup")
            .map(|(at, name)| {
                if name.is_empty() || name.contains(',') {
                    Err(diagnostic(source, section, at, "invalid VariantGroup"))
                } else {
                    Ok(name)
                }
            })
            .transpose()?;
        if let Some(group) = group {
            groups.insert((template.0, name.to_owned()), group);
        }
        let span = Span::parse(fields, source, section, entry.line, mode)?;
        let mask = Mask::parse(fields, source, section, "AlphaImage")?;
        let flash = if mask.is_some() && fields.contains_key("AlphaImage.LightFlash") {
            effects::flag(fields, source, section, "AlphaImage.LightFlash")?
        } else {
            detail.warhead_particles && matches!(trigger, Trigger::Death { .. })
        };
        let mut motion = particle_motion(fields, source, section, entry.line, clips, limit, mask)?;
        // Suppressing a pulse must not switch its carrier to a different integrator.
        if flash
            && !detail.flashes
            && let Some(spec) = motion.as_mut()
        {
            Arc::make_mut(spec).mask = None;
        }
        let period = effects::bounded(fields, source, section, "Period", 4, 1..=600)?;
        let count = effects::bounded(fields, source, section, "Count", 1, 1..=16)?;
        let min_count = effects::bounded(fields, source, section, "MinCount", count, 1..=count)?;
        let lifetime = effects::bounded(fields, source, section, "Lifetime", 30u16, 1..=3600)?;
        let lifetime_max = effects::bounded(
            fields,
            source,
            section,
            "LifetimeMax",
            lifetime,
            lifetime..=3600,
        )?;
        let color = effects::color(fields, source, section, "Color", [160, 160, 160])?;
        let offset = vector(fields, source, section, "Offset", [0_i16; 3])?;
        let offset_facing = match fields
            .remove("OffsetFacing")
            .map(|(_, value)| value)
            .as_deref()
            .unwrap_or(if !periodic { "World" } else { "Body" })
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
        let velocity = vector(
            fields,
            source,
            section,
            "Velocity",
            if motion.as_ref().is_some_and(|m| m.above_surface.is_some()) {
                [0; 3]
            } else {
                [0_i16, 0, 4]
            },
        )?;
        if motion.as_ref().is_some_and(|m| m.above_surface.is_some())
            && (mode != EmitterMode::Point
                || velocity[2] != 0
                || offset[2] != 0
                || motion
                    .as_ref()
                    .is_some_and(|m| m.wind[2] != 0 || m.scatter[2] != 0))
        {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "SurfaceHeight requires point emission without vertical motion or offset",
            ));
        }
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
            health_at_least,
            health_at_most,
            chance,
            limit,
            motion,
            variant: None,
            period,
            count,
            min_count,
            trigger,
            span,
            lifetime_max,
            lifetime,
            color,
            offset,
            offset_facing,
            velocity,
            speed,
            along,
        });
    }
    for (id, entries) in result.iter_mut().enumerate() {
        // Keep the hot, continuously sampled subset contiguous.
        entries.sort_unstable_by(|a, b| {
            b.periodic()
                .cmp(&a.periodic())
                .then_with(|| a.name.cmp(&b.name))
        });
        let mut choices = BTreeMap::new();
        for (index, style) in entries.iter().enumerate() {
            if let Some(group) = groups.get(&(id as u32, style.name.clone())) {
                choices.entry(group).or_insert_with(Vec::new).push(index);
            }
        }
        for (serial, indices) in choices.values().enumerate() {
            let n = indices.len();
            if n < 2 {
                return Err(diagnostic(
                    source,
                    "Emitter",
                    0,
                    "VariantGroup requires at least two emitters on its host",
                ));
            }
            for (rank, &index) in indices.iter().enumerate() {
                let first = &entries[indices[0]];
                let style = &entries[index];
                if (
                    style.mode,
                    style.tag,
                    style.health_at_least,
                    style.health_at_most,
                    style.health_below,
                ) != (
                    first.mode,
                    first.tag,
                    first.health_at_least,
                    first.health_at_most,
                    first.health_below,
                ) {
                    return Err(diagnostic(
                        source,
                        "Emitter",
                        0,
                        "variant activation conditions must agree",
                    ));
                }
                entries[index].variant = Some((serial as u8, rank as u8, n as u8));
            }
        }
    }
    Ok(result)
}

fn particle_motion(
    fields: &mut Fields,
    src: &str,
    sec: &str,
    line: usize,
    clips: &[Clip],
    limit: u16,
    mask: Option<Mask>,
) -> Result<Option<Arc<ParticleMotion>>, IniError> {
    let before = fields.len();
    let clip = |fields: &mut Fields, key: &str| {
        fields
            .remove(key)
            .map(|(at, name)| {
                clips.iter().position(|c| c.name == name).ok_or_else(|| {
                    diagnostic(src, sec, at, format!("unknown {key} animation {name}"))
                })
            })
            .transpose()
    };
    let animation = clip(fields, "Animation")?;
    let repeat = effects::flag(fields, src, sec, "RepeatAnimation")?;
    let tail = clip(fields, "TailAnimation")?
        .map(|id| -> Result<_, IniError> {
            let range = vector(fields, src, sec, "TailTicks", [0u16; 2])?;
            if range[0] == 0 || range[0] > range[1] || range[1] > 3600 {
                return Err(diagnostic(
                    src,
                    sec,
                    line,
                    "TailTicks needs ordered minimum,maximum in 1..3600",
                ));
            }
            Ok((id, range))
        })
        .transpose()?;
    if (repeat || tail.is_some()) && animation.is_none() || tail.is_some() && !repeat {
        return Err(diagnostic(
            src,
            sec,
            line,
            "TailAnimation needs a repeating Animation",
        ));
    }
    let drift = fields
        .contains_key("Drift")
        .then(|| vector(fields, src, sec, "Drift", [0u16; 3]))
        .transpose()?;
    if let Some([max, interval, odds]) = drift
        && (!(1..=256).contains(&max) || !(1..=600).contains(&interval) || odds == 0)
    {
        return Err(diagnostic(
            src,
            sec,
            line,
            "Drift needs speed 1..256, interval 1..600 and positive odds",
        ));
    }
    let above_surface = fields
        .contains_key("SurfaceHeight")
        .then(|| effects::bounded(fields, src, sec, "SurfaceHeight", 0i16, 0..=4096))
        .transpose()?;
    if above_surface.is_some()
        && ["SpawnLift", "Bounces", "Gravity", "ImpactAnimation"]
            .iter()
            .any(|key| fields.contains_key(*key))
    {
        return Err(diagnostic(
            src,
            sec,
            line,
            "SurfaceHeight replaces vertical flight and collision fields",
        ));
    }
    let impact = clip(fields, "ImpactAnimation")?;
    let child = clip(fields, "ChildAnimation")?
        .map(|id| -> Result<_, IniError> {
            let ticks = effects::bounded(fields, src, sec, "ChildInterval", 1u16, 1..=600)?;
            Ok((id, ticks))
        })
        .transpose()?;
    let wind = vector(fields, src, sec, "Wind", [0_i16; 3])?;
    let scatter = vector(fields, src, sec, "Scatter", [0_u16; 3])?;
    if wind.iter().any(|v| v.unsigned_abs() > 256) || scatter.iter().any(|v| *v > 4096) {
        return Err(diagnostic(src, sec, line, "Wind or Scatter exceeds bounds"));
    }
    let radius = effects::bounded(fields, src, sec, "SpawnRadius", 0, 0..=4096)?;
    let lift = effects::bounded(fields, src, sec, "SpawnLift", 0, -4096..=4096)?;
    let gravity = effects::bounded(fields, src, sec, "Gravity", 0, -256..=256)?;
    let deceleration = effects::bounded(fields, src, sec, "Deceleration", 0, 0..=25600)?;
    let drag = effects::bounded(fields, src, sec, "Drag", 0, 0..=1000)?;
    let bounces = effects::bounded(fields, src, sec, "Bounces", 0, 0..=8)?;
    let restitution = if bounces != 0 {
        effects::bounded(fields, src, sec, "Restitution", 50, 1..=100)?
    } else {
        0
    };
    let mut colors = Vec::new();
    let color_rate = if let Some((at, list)) = fields.remove("ColorList") {
        for c in list.split(',') {
            colors.push(
                effects::rgb_hex(c.trim())
                    .ok_or_else(|| diagnostic(src, sec, at, "invalid ColorList"))?,
            );
        }
        if !(2..=16).contains(&colors.len()) || animation.is_some() || fields.contains_key("Color")
        {
            return Err(diagnostic(
                src,
                sec,
                at,
                "ColorList requires 2..16 colors and replaces Color or Animation",
            ));
        }
        effects::bounded(fields, src, sec, "ColorRate", 100, 1..=100)?
    } else {
        0
    };
    let size = if animation.is_none() {
        effects::bounded(fields, src, sec, "Size", 2, 1..=16)?
    } else {
        0
    };
    if before == fields.len() && limit == 2048 && mask.is_none() {
        return Ok(None);
    }
    Ok(Some(Arc::new(ParticleMotion {
        mask,
        repeat,
        tail,
        drift,
        above_surface,
        lift,
        animation,
        wind,
        gravity,
        deceleration,
        drag,
        scatter,
        radius,
        bounces,
        restitution,
        child,
        impact,
        colors,
        color_rate,
        size,
    })))
}
