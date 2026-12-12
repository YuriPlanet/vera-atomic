// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only layer selection using existing rule observations.
use crate::ini::{Fields, IniError, diagnostic, number};
use engine_schema::{CounterId, Rules, Scope, Symbols, TagId, TemplateId};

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

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LayerState {
    pub slot: Option<String>,
    pub priority: i32,
    pub replace_body: bool,
    pub replaces: Option<TemplateId>,
    pub on_blueprint_placed: bool,
    pub tag: Option<TagId>,
    pub not_tag: Option<TagId>,
    pub health_at_most: Option<u8>,
    pub health_above: Option<u8>,
    pub owner_compare: Option<(CounterId, CounterId, bool)>,
    pub producing: Option<bool>,
    pub unloading: Option<bool>,
    pub servicing: Option<bool>,
    pub ticks_by_rate: Option<[u16; 6]>,
    pub delivery: Option<bool>,
    pub pause_tag: Option<TagId>,
    pub pause_compare: Option<(CounterId, CounterId, bool)>,
    pub sync_body: bool,
    pub playback: Playback,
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
            "Order" | "Pickable" | "Facing" | "DepthMode" | "DepthBias" | "DepthOffset"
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
    let on_blueprint_placed = match fields.remove("When.Event") {
        None => false,
        Some((_, value)) if value == "BlueprintPlaced" => true,
        Some((at, _)) => {
            return Err(diagnostic(
                source,
                section,
                at,
                "When.Event must be BlueprintPlaced",
            ));
        }
    };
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
    if replaces.is_some() && on_blueprint_placed {
        return Err(diagnostic(
            source,
            section,
            line,
            "When.Event and When.Replaces are mutually exclusive",
        ));
    }
    if (playback == Playback::OnceThenHide) != (replaces.is_some() || on_blueprint_placed) {
        return Err(diagnostic(
            source,
            section,
            line,
            "OnceThenHide requires When.Replaces or When.Event; either requires OnceThenHide",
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
    let producing = flag(fields, "When.Producing")?;
    let unloading = flag(fields, "When.Unloading")?;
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
    Ok(LayerState {
        producing,
        unloading,
        servicing: flag(fields, "When.Servicing")?,
        ticks_by_rate: fields
            .remove("Idle.TicksByRate")
            .map(|(at, text)| {
                let invalid = || {
                    diagnostic(
                        source,
                        section,
                        at,
                        "Idle.TicksByRate requires six positive frame delays",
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
            .transpose()?,
        delivery,
        slot,
        priority,
        replace_body,
        replaces,
        on_blueprint_placed,
        tag,
        not_tag,
        health_at_most,
        health_above,
        owner_compare,
        pause_tag,
        pause_compare,
        sync_body,
        playback,
    })
}
