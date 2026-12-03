// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Parse frame layouts shared by inline animation and named sequences.
use crate::{
    ini::{Fields, IniError, diagnostic as error, number},
    visuals::FrameLayout,
};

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
        || (!vxl && f.facings > 1 && f.facing_stride < f.frames)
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

#[derive(Clone, Copy)]
pub(super) struct Clips {
    pub(super) idle: FrameLayout,
    pub(super) moving: Option<FrameLayout>,
    pub(super) fire: Option<FrameLayout>,
    pub(super) inf_death: Option<FrameLayout>,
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
    Ok(Clips {
        idle,
        moving: optional(fields, "Move.", idle)?,
        fire: optional(fields, "Fire.", idle)?,
        inf_death: optional(fields, "InfDeath.", defaults)?,
    })
}
