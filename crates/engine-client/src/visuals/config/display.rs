// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Authored display order is independent of simulation layers and artwork depth.
use crate::{
    ini::{Fields, IniError, diagnostic},
    sprite::DisplayBand,
};

pub(super) fn parse(
    fields: &mut Fields,
    source: &str,
    section: &str,
) -> Result<Option<DisplayBand>, IniError> {
    let Some((at, layer)) = fields.remove("DisplayLayer") else {
        return Ok(None);
    };
    if fields.contains_key("AirBands") {
        return Err(diagnostic(
            source,
            section,
            at,
            "DisplayLayer and AirBands are mutually exclusive",
        ));
    }
    Ok(Some(match layer.as_str() {
        "Underground" => DisplayBand::Underground,
        "Surface" => DisplayBand::Surface,
        "Ground" => DisplayBand::Ground,
        "Air" => DisplayBand::Air,
        "Top" => DisplayBand::Top,
        _ => {
            return Err(diagnostic(
                source,
                section,
                at,
                "DisplayLayer must be Underground, Surface, Ground, Air or Top",
            ));
        }
    }))
}
