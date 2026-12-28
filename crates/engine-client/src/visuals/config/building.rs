// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only layer selection using existing rule observations.
use crate::ini::{Fields, IniError, diagnostic, number};
use engine_schema::{CounterId, Rules, Scope, Symbols, TagId, TemplateId};

mod placement;
mod rearm;
mod service;
pub(crate) use placement::Placement;

const MAX_LAYERS: usize = 64;
const MAX_DEPTH_OFFSET: u32 = 256;

pub(super) fn depth_bias(
    fields: &mut Fields,
    source: &str,
    section: &str,
    parent: Option<&super::VisualDef>,
) -> Result<i32, IniError> {
    let absolute = fields.remove("DepthBias");
    let relative = fields.remove("DepthOffset");
    let (key, (at, text)) = match (absolute, relative) {
        (None, None) => return Ok(0),
        (Some(_), Some((at, _))) => {
            return Err(diagnostic(
                source,
                section,
                at,
                "DepthOffset cannot be combined with DepthBias",
            ));
        }
        (Some(value), None) => ("DepthBias", value),
        (None, Some(value)) => ("DepthOffset", value),
    };

    let value = text.parse::<i32>().map_err(|_| {
        diagnostic(
            source,
            section,
            at,
            format!("{key} must be a signed integer"),
        )
    })?;
    let bias = if key == "DepthOffset" {
        let parent = parent
            .ok_or_else(|| diagnostic(source, section, at, "DepthOffset requires a Layer"))?;
        if value.unsigned_abs() > MAX_DEPTH_OFFSET {
            return Err(diagnostic(
                source,
                section,
                at,
                format!("DepthOffset is limited to +/−{MAX_DEPTH_OFFSET}"),
            ));
        }
        parent.depth_bias + value
    } else {
        value
    };
    if bias.unsigned_abs() > 8192 {
        return Err(diagnostic(
            source,
            section,
            at,
            "resolved depth bias is outside the supported range",
        ));
    }
    Ok(bias)
}

pub(super) fn check_limit(
    source: &str,
    section: &str,
    line: usize,
    count: usize,
) -> Result<(), IniError> {
    if count > MAX_LAYERS {
        return Err(diagnostic(
            source,
            section,
            line,
            "at most 64 layers per template including generated parts",
        ));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Playback {
    #[default]
    Loop,
    Once,
    OnceThenHide,
    Reverse,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Audience {
    #[default]
    All,
    Allies,
    Owner,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PairOffset {
    pub group: String,
    pub pixels: [i16; 2],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LayerState {
    pub slot: Option<String>,
    pub priority: i32,
    pub replace_body: bool,
    pub replaces: Option<TemplateId>,
    pub event: Option<Placement>,
    pub exit_ability: Option<u32>,
    pub tag: Option<TagId>,
    pub delivery_age: Option<std::ops::Range<u32>>,
    pub condition: Option<engine_schema::ConditionId>,
    pub exhausted: Option<TemplateId>,
    pub not_tag: Option<TagId>,
    /// Terrain condition for a layer: -1 matches any non-water surface.
    pub water_type: Option<i8>,
    pub health_at_most: Option<u8>,
    pub health_above: Option<u8>,
    pub owner_compare: Option<(CounterId, CounterId, bool)>,
    pub audience: Audience,
    pub pair_offset: Option<PairOffset>,
    pub variant: Option<[u8; 3]>,
    pub cycles: Option<[u16; 6]>,
    pub charging: Option<engine_schema::AbilityId>,
    pub rearm: Option<rearm::Stage>,
    pub producing: Option<bool>,
    pub unloading: Option<ExitFilter>,
    pub servicing: Option<bool>,
    pub service_client: Option<service::Client>,
    pub ticks_by_rate: Option<[u16; 6]>,
    pub delivery: Option<bool>,
    pub pause_tag: Option<TagId>,
    pub pause_compare: Option<(CounterId, CounterId, bool)>,
    pub sync_body: bool,
    pub playback: Playback,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ExitFilter {
    Closed,
    Open,
    Product { tag: TagId, required: bool },
}

#[cfg(feature = "window")]
impl ExitFilter {
    pub(crate) fn matches(self, product: Option<u32>, rules: Option<&Rules>) -> bool {
        match self {
            Self::Closed => product.is_none(),
            Self::Open => product.is_some(),
            Self::Product { tag, required } => rules
                .zip(product)
                .and_then(|(r, id)| r.templates().get(id as usize))
                .is_some_and(|unit| unit.tags.contains(&tag) == required),
        }
    }
}

pub(super) fn validate_replacement(
    fields: &Fields,
    source: &str,
    section: &str,
) -> Result<(), IniError> {
    if fields
        .get("FrameSync")
        .is_some_and(|(_, value)| value == "Body")
    {
        for (key, (line, _)) in fields {
            if matches!(
                key.as_str(),
                "Playback" | "Sequence" | "FacingCount" | "FacingMap"
            ) || ["Pause.", "Idle.", "Move.", "Fire.", "InfDeath.", "Action."]
                .iter()
                .any(|prefix| key.starts_with(prefix))
            {
                return Err(diagnostic(
                    source,
                    section,
                    *line,
                    format!("{key} conflicts with FrameSync=Body"),
                ));
            }
        }
    }
    if fields
        .get("Playback")
        .is_some_and(|(_, value)| matches!(value.as_str(), "Once" | "OnceThenHide" | "Reverse"))
        || fields.keys().any(|key| key.starts_with("Pause."))
    {
        for (key, (line, _)) in fields {
            if key.starts_with("Move.") || key.starts_with("Fire.") {
                return Err(diagnostic(
                    source,
                    section,
                    *line,
                    format!("{key} conflicts with idle-only playback"),
                ));
            }
        }
    }
    if !fields
        .get("Role")
        .is_some_and(|(_, value)| value == "ReplaceBody")
    {
        return Ok(());
    }
    for (key, (line, _)) in fields {
        if matches!(
            key.as_str(),
            "Order" | "Pickable" | "Facing" | "DepthMode" | "DepthOffset"
        ) || key.starts_with("Recoil.")
        {
            return Err(diagnostic(
                source,
                section,
                *line,
                format!("{key} is inherited by ReplaceBody"),
            ));
        }
    }
    Ok(())
}

pub(super) fn validate_clips(
    fields: &Fields,
    source: &str,
    section: &str,
    line: usize,
    motion: bool,
) -> Result<(), IniError> {
    if motion
        && (fields.get("Playback").is_some_and(|(_, value)| {
            matches!(value.as_str(), "Once" | "OnceThenHide" | "Reverse")
        }) || fields.contains_key("Idle.TicksByRate")
            || fields.keys().any(|key| key.starts_with("Pause.")))
    {
        return Err(diagnostic(
            source,
            section,
            line,
            "idle-only Playback or Pause cannot use motion or fire sequence clips",
        ));
    }
    Ok(())
}

pub(super) fn validate_sync_facing(
    source: &str,
    section: &str,
    line: usize,
    primary: &super::VisualDef,
    previous: &[super::VisualLayer],
    next: &super::VisualLayer,
) -> Result<(), IniError> {
    if primary.body_turn_per_tick == 0 {
        return Ok(());
    }
    let sync = next.state.sync_body || previous.iter().any(|layer| layer.state.sync_body);
    let multi = primary.layouts().any(|layout| layout.facings > 1)
        || previous
            .iter()
            .chain(std::iter::once(next))
            .filter(|layer| layer.state.replace_body)
            .any(|layer| layer.visual.layouts().any(|layout| layout.facings > 1));
    if sync && multi {
        return Err(diagnostic(
            source,
            section,
            line,
            "FrameSync cannot combine interpolated body turning with multiple facings",
        ));
    }
    Ok(())
}

pub(super) fn comparison(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    rules: &Rules,
    symbols: &Symbols,
    prefix: &str,
) -> Result<Option<(CounterId, CounterId, bool)>, IniError> {
    let left = fields.remove(&format!("{prefix}.OwnerCounter"));
    let below = fields.remove(&format!("{prefix}.OwnerBelow"));
    let at_least = fields.remove(&format!("{prefix}.OwnerAtLeast"));
    let (left, right, below) = match (left, below, at_least) {
        (None, None, None) => return Ok(None),
        (Some(left), Some(right), None) => (left, right, true),
        (Some(left), None, Some(right)) => (left, right, false),
        _ => {
            return Err(diagnostic(
                source,
                section,
                line,
                format!("{prefix}.OwnerCounter requires exactly one owner comparison"),
            ));
        }
    };
    let counter = |(at, name): (usize, String)| {
        symbols
            .counter(&name)
            .filter(|id| {
                rules
                    .counters()
                    .get(id.0 as usize)
                    .is_some_and(|counter| counter.scope == Scope::House)
            })
            .ok_or_else(|| {
                diagnostic(
                    source,
                    section,
                    at,
                    "owner comparison requires House counters",
                )
            })
    };
    Ok(Some((counter(left)?, counter(right)?, below)))
}

mod descent;

pub(super) fn compile(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    rules: &Rules,
    symbols: &Symbols,
) -> Result<LayerState, IniError> {
    let slot = fields
        .remove("Slot")
        .map(|(at, value)| {
            if value.is_empty() || value.contains(':') {
                Err(diagnostic(
                    source,
                    section,
                    at,
                    "Slot requires a name without colon",
                ))
            } else {
                Ok(value)
            }
        })
        .transpose()?;
    let priority = number(fields, source, section, "Priority", 0)?;
    let replace_body = match fields.remove("Role") {
        None => false,
        Some((_, value)) if value == "Overlay" => false,
        Some((_, value)) if value == "ReplaceBody" => true,
        Some((at, _)) => {
            return Err(diagnostic(
                source,
                section,
                at,
                "Role must be Overlay or ReplaceBody",
            ));
        }
    };
    if replace_body && slot.is_some() {
        return Err(diagnostic(
            source,
            section,
            line,
            "ReplaceBody uses the shared body slot",
        ));
    }
    let mut tag_field = |key: &str| -> Result<Option<TagId>, IniError> {
        fields
            .remove(key)
            .map(|(at, value)| {
                symbols
                    .tag(&value)
                    .ok_or_else(|| diagnostic(source, section, at, format!("unknown {key} tag")))
            })
            .transpose()
    };
    let tag = tag_field("When.Tag")?;
    let not_tag = tag_field("When.NotTag")?;
    let exit_tag = tag_field("When.ExitTag")?;
    let not_exit_tag = tag_field("When.NotExitTag")?;
    let water_type = fields
        .remove("When.WaterType")
        .map(|(at, value)| match value.as_str() {
            "Clear" => Ok(0),
            "Road" => Ok(1),
            "Rough" => Ok(2),
            "Water" => Ok(3),
            "Beach" => Ok(4),
            "Rock" => Ok(5),
            "Cliff" => Ok(6),
            "Ice" => Ok(7),
            "Paving" => Ok(8),
            "Land" => Ok(-1),
            _ => Err(diagnostic(
                source,
                section,
                at,
                "When.WaterType requires a terrain land type name or Land",
            )),
        })
        .transpose()?;
    if tag.is_some() && tag == not_tag {
        return Err(diagnostic(
            source,
            section,
            line,
            "When.Tag and When.NotTag must differ",
        ));
    }
    let mut health = |key: &str| -> Result<Option<u8>, IniError> {
        fields
            .remove(key)
            .map(|(at, value)| {
                value
                    .parse::<u8>()
                    .ok()
                    .filter(|v| *v <= 100)
                    .ok_or_else(|| {
                        diagnostic(source, section, at, format!("{key} must be 0..=100"))
                    })
            })
            .transpose()
    };
    let health_at_most = health("When.HealthAtMost")?;
    let health_above = health("When.HealthAbove")?;
    if health_at_most
        .zip(health_above)
        .is_some_and(|(max, min)| min >= max)
    {
        return Err(diagnostic(source, section, line, "empty health interval"));
    }
    let owner_compare = comparison(fields, source, section, line, rules, symbols, "When")?;
    let pause_compare = comparison(fields, source, section, line, rules, symbols, "Pause")?;
    let pause_tag = fields
        .remove("Pause.Tag")
        .map(|(at, value)| {
            symbols
                .tag(&value)
                .ok_or_else(|| diagnostic(source, section, at, "unknown Pause.Tag tag"))
        })
        .transpose()?;
    let sync_body = match fields.remove("FrameSync") {
        None => false,
        Some((_, value)) if value == "Independent" => false,
        Some((_, value)) if value == "Body" => true,
        Some((at, _)) => {
            return Err(diagnostic(
                source,
                section,
                at,
                "FrameSync must be Independent or Body",
            ));
        }
    };
    if sync_body && replace_body {
        return Err(diagnostic(
            source,
            section,
            line,
            "ReplaceBody cannot synchronize to itself",
        ));
    }
    let replaces = fields
        .remove("When.Replaces")
        .map(|(at, value)| {
            symbols
                .template(&value)
                .ok_or_else(|| diagnostic(source, section, at, "unknown When.Replaces template"))
        })
        .transpose()?;
    let event = placement::parse(fields, source, section, symbols)?;
    let playback = match fields.remove("Playback") {
        None => Playback::Loop,
        Some((_, value)) if value == "Loop" => Playback::Loop,
        Some((_, value)) if value == "Once" => Playback::Once,
        Some((_, value)) if value == "OnceThenHide" => Playback::OnceThenHide,
        Some((_, value)) if value == "Reverse" => Playback::Reverse,
        Some((at, _)) => {
            return Err(diagnostic(
                source,
                section,
                at,
                "Playback must be Loop, Once, OnceThenHide or Reverse",
            ));
        }
    };
    if replaces.is_some() && event.is_some() {
        return Err(diagnostic(
            source,
            section,
            line,
            "When.Event and When.Replaces are mutually exclusive",
        ));
    }
    let service_client = service::read(fields, source, section, symbols, playback)?;
    if service_client.is_some()
        && (replaces.is_some() || event.is_some() || sync_body || replace_body)
    {
        return Err(diagnostic(
            source,
            section,
            line,
            "When.ServiceClient requires an independent mounted layer without another trigger",
        ));
    }
    if (playback == Playback::OnceThenHide)
        != (replaces.is_some()
            || event.is_some()
            || service_client.is_some_and(|c| c.edge.is_some()))
    {
        return Err(diagnostic(
            source,
            section,
            line,
            "OnceThenHide requires When.Replaces, When.Event or a When.ServiceClient edge and vice versa",
        ));
    }
    let flag = |fields: &mut Fields, key: &str| {
        Ok(match fields.remove(key) {
            None => None,
            Some((_, v)) if v == "yes" => Some(true),
            Some((_, v)) if v == "no" => Some(false),
            Some((at, _)) => {
                return Err(diagnostic(
                    source,
                    section,
                    at,
                    format!("{key} requires yes or no"),
                ));
            }
        })
    };
    let exit_ability = fields
        .remove("ReverseOnAbility")
        .map(|(at, name)| {
            if !replace_body
                || playback != Playback::OnceThenHide
                || fields.contains_key("Idle.TicksByRate")
            {
                return Err(diagnostic(
                    source,
                    section,
                    at,
                    "ReverseOnAbility requires a fixed-rate OnceThenHide body replacement",
                ));
            }
            symbols
                .ability(&name)
                .map(|id| id.0)
                .ok_or_else(|| diagnostic(source, section, at, "unknown removal ability"))
        })
        .transpose()?;
    let charging = fields
        .remove("When.Charging")
        .map(|(at, name)| {
            let id = symbols
                .ability(&name)
                .ok_or_else(|| diagnostic(source, section, at, "unknown charging ability"))?;
            let ability = &rules.abilities[id.0 as usize];
            if ability.queue_manager.is_some()
                || ability.charge_time.unwrap_or(0) <= 0
                || playback != Playback::Once
                || pause_tag.is_some()
                || pause_compare.is_some()
                || fields.contains_key("Idle.TicksByRate")
            {
                return Err(diagnostic(
                    source,
                    section,
                    at,
                    "When.Charging requires a direct charged ability and fixed-tick Playback=Once",
                ));
            }
            Ok(id)
        })
        .transpose()?;
    let producing = flag(fields, "When.Producing")?;
    let unloading = match (flag(fields, "When.Unloading")?, exit_tag, not_exit_tag) {
        (None, None, None) => None,
        (Some(false), None, None) => Some(ExitFilter::Closed),
        (Some(true), None, None) => Some(ExitFilter::Open),
        (Some(true), Some(tag), None) | (Some(true), None, Some(tag)) => {
            Some(ExitFilter::Product {
                tag,
                required: exit_tag.is_some(),
            })
        }
        _ => {
            return Err(diagnostic(
                source,
                section,
                line,
                "When.ExitTag or When.NotExitTag requires When.Unloading=yes and cannot be combined",
            ));
        }
    };
    let delivery = match fields.remove("When.Delivery") {
        None => None,
        Some((_, v)) if v == "Docked" => Some(true),
        Some((_, v)) if v == "Approaching" => Some(false),
        Some((at, _)) => {
            return Err(diagnostic(
                source,
                section,
                at,
                "When.Delivery requires Docked or Approaching",
            ));
        }
    };
    let cycles = fields
        .remove("Idle.CycleByRate")
        .map(|(at, text)| {
            let err = || {
                diagnostic(
                    source,
                    section,
                    at,
                    "expected six cycle durations >=2 for a looping layer",
                )
            };
            let values: [u16; 6] = text
                .split(',')
                .map(|s| s.trim().parse())
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| err())?
                .try_into()
                .map_err(|_| err())?;
            if values.iter().any(|&v| v < 2)
                || playback != Playback::Loop
                || fields.contains_key("Idle.TicksByRate")
                || pause_tag.is_some()
                || pause_compare.is_some()
            {
                return Err(err());
            }
            Ok(values)
        })
        .transpose()?;
    let variant = fields
        .remove("When.Variant")
        .map(|(at, text)| {
            let err = || {
                diagnostic(
                    source,
                    section,
                    at,
                    "invalid layer variant index,count,phase",
                )
            };
            let parts: [u8; 3] = text
                .split(',')
                .map(|s| s.trim().parse())
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| err())?
                .try_into()
                .map_err(|_| err())?;
            if parts[0] >= parts[1] {
                return Err(err());
            }
            Ok(parts)
        })
        .transpose()?;
    let delivery_age = descent::read(
        fields,
        source,
        section,
        playback == Playback::Loop
            && charging.is_none()
            && !sync_body
            && pause_tag.is_none()
            && pause_compare.is_none()
            && !fields.contains_key("Idle.TicksByRate")
            && cycles.is_none()
            && delivery.is_none(),
    )?;
    Ok(LayerState {
        audience: match fields.remove("When.Audience") {
            None => Audience::All,
            Some((_, value)) if value == "All" => Audience::All,
            Some((_, value)) if value == "Owner" => Audience::Owner,
            Some((_, value)) if value == "Allies" => Audience::Allies,
            Some((at, _)) => {
                return Err(diagnostic(
                    source,
                    section,
                    at,
                    "When.Audience requires All, Allies or Owner",
                ));
            }
        },
        pair_offset: fields
            .remove("PairOffset")
            .map(|(at, v)| {
                let invalid = || {
                    diagnostic(
                        source,
                        section,
                        at,
                        "PairOffset requires group,x,y with offsets in -1024..1024",
                    )
                };
                let mut items = v.split(',').map(str::trim);
                let group = items
                    .next()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(invalid)?
                    .to_owned();
                let mut offset = || {
                    items
                        .next()?
                        .parse::<i16>()
                        .ok()
                        .filter(|value| (-1024..=1024).contains(value))
                };
                let pixels = [offset().ok_or_else(invalid)?, offset().ok_or_else(invalid)?];
                if items.next().is_some() {
                    return Err(invalid());
                }
                Ok(PairOffset { group, pixels })
            })
            .transpose()?,
        variant,
        cycles,
        charging,
        rearm: rearm::read(fields, source, section, symbols, rules)?,
        producing,
        unloading,
        servicing: flag(fields, "When.Servicing")?,
        service_client,
        ticks_by_rate: super::animations::frame_delays(
            fields,
            source,
            section,
            "Idle.TicksByRate",
        )?,
        delivery,
        slot,
        exhausted: fields
            .remove("When.LaunchExhausted")
            .map(|(at, name)| {
                symbols
                    .template(&name)
                    .filter(|&id| rules.launch_queue(id).is_some())
                    .ok_or_else(|| {
                        diagnostic(
                            source,
                            section,
                            at,
                            "When.LaunchExhausted requires a projectile with a retained queue",
                        )
                    })
            })
            .transpose()?,
        condition: fields
            .remove("When.Condition")
            .map(|(at, name)| {
                symbols
                    .iter()
                    .find(|s| s.kind == engine_schema::RuleKind::Condition && s.name == name)
                    .map(|s| engine_schema::ConditionId(s.id))
                    .ok_or_else(|| diagnostic(source, section, at, "unknown When.Condition"))
            })
            .transpose()?,
        priority,
        replace_body,
        replaces,
        event,
        exit_ability,
        delivery_age,
        tag,
        not_tag,
        water_type,
        health_at_most,
        health_above,
        owner_compare,
        pause_tag,
        pause_compare,
        sync_body,
        playback,
    })
}
