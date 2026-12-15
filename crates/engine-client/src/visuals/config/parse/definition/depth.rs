// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Parse sprite depth alignment and building body selection.
use super::*;

pub(super) fn air_bands(
    fields: &mut Fields,
    source: &str,
    section: &str,
    invalid_host: bool,
) -> Result<Option<[u16; 2]>, IniError> {
    let Some((line, text)) = fields.remove("AirBands") else {
        return Ok(None);
    };
    let [air, top] = array(source, section, line, "AirBands", &text)?;
    if invalid_host || air < 0 || air > top || top > u16::MAX as i32 {
        return Err(error(
            source,
            section,
            line,
            "AirBands requires a mobile primary and 0 <= air <= top <= 65535 leptons",
        ));
    }
    Ok(Some([air as u16, top as u16]))
}

pub(super) struct Input<'a> {
    pub source: &'a str,
    pub section: &'a str,
    pub line: usize,
    pub vxl: bool,
    pub primary: Option<&'a VisualDef>,
    pub footprint: &'a [(i32, i32)],
    pub is_layer: bool,
}

pub(super) fn compile(
    fields: &mut Fields,
    input: Input<'_>,
) -> Result<(ShpDepthMode, bool, i32), IniError> {
    let Input {
        source,
        section,
        line,
        vxl,
        primary,
        footprint,
        is_layer,
    } = input;
    let depth_field = fields.remove("DepthMode");
    let default_mode = if vxl && primary.is_some_and(|def| def.depth_mode == ShpDepthMode::Flat) {
        "Flat"
    } else {
        "Vertical"
    };
    let (depth_line, depth_text) = depth_field
        .as_ref()
        .map_or((line, default_mode), |(at, value)| (*at, value.as_str()));
    if vxl && !matches!(depth_text, "Vertical" | "Flat") {
        return Err(error(
            source,
            section,
            depth_line,
            "VXL depth requires Vertical or Flat",
        ));
    }
    let point_move = fields.remove("ZShapePointMove");
    if let Some((at, _)) = &point_move
        && (depth_text != "Building" || is_layer)
    {
        return Err(error(
            source,
            section,
            *at,
            "ZShapePointMove requires a primary Building depth",
        ));
    }
    let depth_mode = match depth_text {
        "Vertical" => ShpDepthMode::Vertical,
        "Flat" => ShpDepthMode::Flat,
        "Ground" => ShpDepthMode::Ground,
        "Building" => {
            let alignment = if let Some(parent) = primary {
                let ShpDepthMode::Building(alignment) = parent.depth_mode else {
                    return Err(error(
                        source,
                        section,
                        depth_line,
                        "Building depth on a layer requires Building depth on its primary Visual",
                    ));
                };
                alignment
            } else {
                if footprint.is_empty() {
                    return Err(error(
                        source,
                        section,
                        depth_line,
                        "Building depth requires a Footprint on the entity",
                    ));
                }
                Alignment {
                    far_cell: footprint
                        .iter()
                        .fold([0, 0], |[x, y], &(dx, dy)| [x.max(dx), y.max(dy)]),
                    use_shape: {
                        let min = footprint.iter().map(|&(x, _)| x).min().unwrap_or(0);
                        let max = footprint.iter().map(|&(x, _)| x).max().unwrap_or(0);
                        i64::from(max) - i64::from(min) < 7
                    },
                    point_move: point_move
                        .map(|(at, value)| array(source, section, at, "ZShapePointMove", &value))
                        .transpose()?
                        .unwrap_or([0, 0]),
                }
            };
            if alignment
                .point_move
                .iter()
                .any(|value| value.unsigned_abs() > 8192)
            {
                return Err(error(
                    source,
                    section,
                    depth_line,
                    "ZShapePointMove is outside the supported range",
                ));
            }
            ShpDepthMode::Building(alignment)
        }
        _ => {
            return Err(error(
                source,
                section,
                depth_line,
                "DepthMode must be Vertical, Flat, Ground or Building",
            ));
        }
    };
    let depth_mode = if fields
        .get("Role")
        .is_some_and(|(_, value)| value == "ReplaceBody")
    {
        primary.expect("replacement is a layer").depth_mode
    } else {
        depth_mode
    };
    let body_half = match fields.remove("BodyHalf") {
        None => !is_layer && matches!(depth_mode, ShpDepthMode::Building(_)),
        Some((_, value)) if value == "yes" && !vxl && !is_layer => true,
        Some((_, value)) if value == "no" && !vxl && !is_layer => false,
        Some((at, _)) => {
            return Err(error(
                source,
                section,
                at,
                "BodyHalf must be yes or no on a primary SHP Visual",
            ));
        }
    };
    let depth_bias =
        crate::visuals::config::building::depth_bias(fields, source, section, primary)?;
    let depth_bias = if fields
        .get("Role")
        .is_some_and(|(_, value)| value == "ReplaceBody")
    {
        primary.expect("replacement is a layer").depth_bias
    } else {
        depth_bias
    };
    Ok((depth_mode, body_half, depth_bias))
}
