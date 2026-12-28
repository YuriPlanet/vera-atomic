// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Parse frame layouts shared by inline animation and named sequences.
use crate::{
    ini::{Fields, IniError, diagnostic as error, number},
    visuals::{
        FrameLayout,
        config::infantry::{ACTION_NAMES, InfantrySequence},
    },
};
use std::sync::Arc;

fn layout(
    fields: &mut Fields,
    source: &str,
    section: &str,
    section_line: usize,
    prefix: &str,
    d: FrameLayout,
    vxl: bool,
) -> Result<FrameLayout, IniError> {
    let f = FrameLayout {
        start: number(fields, source, section, &format!("{prefix}Start"), d.start)?,
        facings: number(
            fields,
            source,
            section,
            &format!("{prefix}Facings"),
            d.facings,
        )?,
        facing_stride: number(
            fields,
            source,
            section,
            &format!("{prefix}Stride"),
            d.facing_stride,
        )?,
        frames: number(
            fields,
            source,
            section,
            &format!("{prefix}Frames"),
            d.frames,
        )?,
        ticks_per_frame: number(
            fields,
            source,
            section,
            &format!("{prefix}Ticks"),
            d.ticks_per_frame,
        )?,
        facing_offset: number(
            fields,
            source,
            section,
            &format!("{prefix}FacingOffset"),
            d.facing_offset,
        )?,
    };
    if !(1..=256).contains(&f.facings)
        || f.frames == 0
        || f.ticks_per_frame == 0
        || f.max_frame(vxl).is_none()
    {
        return Err(error(
            source,
            section,
            section_line,
            format!("invalid {prefix} frame layout"),
        ));
    }
    Ok(f)
}

#[derive(Clone)]
pub(super) struct Clips {
    pub(super) idle: FrameLayout,
    pub(super) moving: Option<FrameLayout>,
    pub(super) fire: Option<FrameLayout>,
    pub(super) inf_death: Option<FrameLayout>,
    pub(super) infantry: Option<Arc<InfantrySequence>>,
}

/// Random-rate, free-running SHP loops keep the first authorized sample as origin.
/// A triggered strip or an attached layer has a separate timing owner.
pub(super) fn idle_ticks_max(
    fields: &mut Fields,
    source: &str,
    section: &str,
    c: &Clips,
) -> Result<Option<u32>, IniError> {
    let Some((line, value)) = fields.remove("Idle.TicksMax") else {
        return Ok(None);
    };
    let allowed =
        c.idle.frames > 1 && c.moving.is_none() && c.fire.is_none() && c.infantry.is_none();
    value
        .parse()
        .ok()
        .filter(|max| allowed && (c.idle.ticks_per_frame..=600).contains(max))
        .map(Some)
        .ok_or_else(|| {
            error(
                source,
                section,
                line,
                "Idle.TicksMax requires an independent SHP loop and Idle.Ticks..600",
            )
        })
}

fn infantry(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    vxl: bool,
) -> Result<Option<Arc<InfantrySequence>>, IniError> {
    if !fields
        .keys()
        .any(|key| key.starts_with("Action.") || key == "FacingCount" || key == "FacingMap")
    {
        return Ok(None);
    }
    if vxl {
        return Err(error(source, section, line, "Action layouts require SHP"));
    }
    let facings: u16 = number(fields, source, section, "FacingCount", 8)?;
    if facings != 8 && facings != 32 {
        return Err(error(source, section, line, "FacingCount must be 8 or 32"));
    }
    let mut facing_map = std::array::from_fn(|i| {
        let direction = (29_u8.wrapping_sub(i as u8)) & 31;
        if facings == 8 {
            direction / 4
        } else {
            direction
        }
    });
    if let Some((at, value)) = fields.remove("FacingMap") {
        let values = value
            .split(',')
            .map(|value| value.trim().parse::<u8>())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| error(source, section, at, "invalid FacingMap"))?;
        facing_map = values
            .try_into()
            .map_err(|_| error(source, section, at, "FacingMap requires 32 slots"))?;
        if facing_map.iter().any(|&slot| u16::from(slot) >= facings) {
            return Err(error(
                source,
                section,
                at,
                "FacingMap slot exceeds FacingCount",
            ));
        }
        if (0..facings).any(|slot| !facing_map.contains(&(slot as u8))) {
            return Err(error(
                source,
                section,
                at,
                "FacingMap must cover every slot",
            ));
        }
    }
    let defaults = FrameLayout {
        start: 0,
        facings,
        facing_stride: 1,
        frames: 1,
        ticks_per_frame: 1,
        facing_offset: 0,
    };
    let mut actions = [None; 42];
    for (index, name) in ACTION_NAMES.iter().enumerate() {
        let prefix = format!("Action.{name}.");
        if fields.keys().any(|key| key.starts_with(&prefix)) {
            let clip = layout(fields, source, section, line, &prefix, defaults, false)?;
            if clip.facings != facings {
                return Err(error(
                    source,
                    section,
                    line,
                    "action Facings must match FacingCount",
                ));
            }
            actions[index] = Some(clip);
        }
    }
    // A replacement layer plays its sole named transition on the local
    // replacement clock. Preserve the common directional layout path.
    if fields.contains_key("When.Replaces")
        && actions.iter().flatten().count() == 1
        && let Some(clip) = actions[27].take().or_else(|| actions[31].take())
    {
        actions[0] = Some(clip);
    }
    if actions[0].is_none() && actions[28].is_none() {
        return Err(error(
            source,
            section,
            line,
            "action sequences require Action.Ready or Action.Deployed",
        ));
    }
    let idle_interval = number(fields, source, section, "IdleInterval", 0u32)?;
    if idle_interval > 0 && actions[9].is_none() {
        return Err(error(
            source,
            section,
            line,
            "IdleInterval requires Action.Idle1",
        ));
    }
    let air_death_speed = if let Some((at, value)) = fields.remove("AirDeath.Speed") {
        let speed = value.parse::<std::num::NonZeroU16>().map_err(|_| {
            error(
                source,
                section,
                at,
                "AirDeath.Speed requires 1..65535 leptons per tick",
            )
        })?;
        for action in [
            InfantrySequence::AIR_DEATH_START,
            InfantrySequence::AIR_DEATH_FALLING,
            InfantrySequence::AIR_DEATH_FINISH,
        ] {
            let index = usize::from(action);
            if actions[index].is_none() {
                return Err(error(
                    source,
                    section,
                    at,
                    format!("AirDeath.Speed requires Action.{}", ACTION_NAMES[index]),
                ));
            }
        }
        Some(speed)
    } else {
        None
    };
    Ok(Some(Arc::new(InfantrySequence {
        idle_interval,
        air_death_speed,
        actions,
        facing_map,
    })))
}

pub(super) fn clips(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    vxl: bool,
) -> Result<Clips, IniError> {
    if vxl
        && let Some((key, (at, _))) = fields.iter().find(|(key, _)| {
            key.starts_with("InfDeath.")
                || matches!(key.as_str(), "Idle.Stride" | "Move.Stride" | "Fire.Stride")
        })
    {
        return Err(error(source, section, *at, format!("{key} requires SHP")));
    }
    let defaults = FrameLayout {
        start: 0,
        facings: if vxl { 32 } else { 1 },
        facing_stride: 1,
        frames: 1,
        ticks_per_frame: 1,
        facing_offset: 0,
    };
    let idle = layout(fields, source, section, line, "Idle.", defaults, vxl)?;
    let optional = |fields: &mut Fields,
                    prefix: &str,
                    fallback: FrameLayout|
     -> Result<Option<FrameLayout>, IniError> {
        if fields.keys().any(|key| key.starts_with(prefix)) {
            Ok(Some(layout(
                fields, source, section, line, prefix, fallback, vxl,
            )?))
        } else {
            Ok(None)
        }
    };
    let infantry = infantry(fields, source, section, line, vxl)?;
    Ok(Clips {
        idle,
        moving: optional(fields, "Move.", idle)?,
        fire: optional(fields, "Fire.", idle)?,
        inf_death: optional(fields, "InfDeath.", defaults)?,
        infantry,
    })
}
