// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Parse sprite depth alignment and building body selection.
use super::*;

fn air_bands(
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
    if vxl && !matches!(depth_text, "Vertical" | "Flat" | "Mounted") {
        return Err(error(
            source,
            section,
            depth_line,
            "VXL depth requires Vertical, Flat or Mounted",
        ));
    }
    let depth_mode = match depth_text {
        "Vertical" => ShpDepthMode::Vertical,
        "Upright" => ShpDepthMode::Upright,
        "Flat" => ShpDepthMode::Flat,
        "Ground" => ShpDepthMode::Ground,
        "Mounted" => {
            let Some(body) =
                primary.filter(|_| fields.get("DepthWrite").is_some_and(|(_, v)| v == "no"))
            else {
                return Err(error(
                    source,
                    section,
                    depth_line,
                    "Mounted requires an overlay with DepthWrite=no",
                ));
            };
            let ShpDepthMode::Building(alignment) = body.depth_mode else {
                return Err(error(
                    source,
                    section,
                    depth_line,
                    "Mounted requires Building depth on the primary",
                ));
            };
            ShpDepthMode::Mounted(alignment, body.depth_bias)
        }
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
                    point_move: [0, 0],
                }
            };
            ShpDepthMode::Building(alignment)
        }
        _ => {
            return Err(error(
                source,
                section,
                depth_line,
                "DepthMode must be Vertical, Upright, Flat, Ground, Building or Mounted",
            ));
        }
    };
    let replacement = primary.filter(|_| {
        fields
            .get("Role")
            .is_some_and(|(_, role)| role == "ReplaceBody")
    });
    let mut depth_mode = replacement.map_or(depth_mode, |body| body.depth_mode);
    if let Some((at, value)) = fields.remove("ZShapePointMove") {
        if let ShpDepthMode::Building(ref mut alignment) = depth_mode
            && (!is_layer || replacement.is_some())
        {
            alignment.point_move = array(source, section, at, "ZShapePointMove", &value)?;
            if alignment.point_move.iter().any(|v| v.unsigned_abs() > 8192) {
                return Err(error(
                    source,
                    section,
                    at,
                    "ZShapePointMove is outside the supported range",
                ));
            }
        } else {
            return Err(error(
                source,
                section,
                at,
                "ZShapePointMove requires a Building primary or its ReplaceBody layer",
            ));
        }
    }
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
    let depth_bias = match (replacement, fields.get("DepthBias")) {
        (Some(body), None) => body.depth_bias,
        (Some(body), Some((at, _))) if !matches!(body.depth_mode, ShpDepthMode::Building(_)) => {
            return Err(error(
                source,
                section,
                *at,
                "DepthBias on ReplaceBody requires Building depth",
            ));
        }
        _ => crate::visuals::config::building::depth_bias(fields, source, section, primary)?,
    };
    Ok((depth_mode, body_half, depth_bias))
}

/// A separately sorted overlay tests the host and terrain without becoming an
/// occluder. Moving assemblies keep sharing their primary's sort key and feet.
pub(super) fn submission(
    fields: &mut Fields,
    source: &str,
    section: &str,
    primary: Option<&VisualDef>,
    static_body: bool,
) -> Result<(bool, i32), IniError> {
    let writes = primary.map_or(static_body, |body| body.writes_depth);
    if let Some((at, value)) = fields.remove("DepthWrite") {
        if !writes
            || fields
                .get("Role")
                .is_some_and(|(_, role)| role == "ReplaceBody")
        {
            return Err(error(
                source,
                section,
                at,
                "DepthWrite requires a static primary or its overlay",
            ));
        }
        match value.as_str() {
            "no" => {
                let sort: i32 = number(fields, source, section, "YSortAdjust", 0)?;
                if sort.unsigned_abs() > 8192 {
                    return Err(error(
                        source,
                        section,
                        at,
                        "YSortAdjust is outside the supported range",
                    ));
                }
                return Ok((false, sort));
            }
            "yes" => {}
            _ => return Err(error(source, section, at, "DepthWrite must be yes or no")),
        }
    }
    if let Some((at, _)) = fields.get("YSortAdjust") {
        return Err(error(
            source,
            section,
            *at,
            "YSortAdjust requires DepthWrite=no",
        ));
    }
    Ok((writes, 0))
}

pub(super) fn front_arc(
    fields: &mut Fields,
    source: &str,
    section: &str,
    vxl: bool,
    mode: ShpDepthMode,
) -> Result<Option<[u8; 2]>, IniError> {
    let Some((line, text)) = fields.remove("FrontArc") else {
        return Ok(None);
    };
    let [start, end] = array(source, section, line, "FrontArc", &text)?;
    if !vxl
        || !matches!(mode, ShpDepthMode::Mounted(..))
        || !(0..32).contains(&start)
        || !(0..32).contains(&end)
        || start == end
    {
        return Err(error(
            source,
            section,
            line,
            "FrontArc requires a mounted VXL and two distinct 0..31 facings",
        ));
    }
    Ok(Some([start as u8, end as u8]))
}

pub(super) fn layers(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    primary: Option<&VisualDef>,
    writes_depth: bool,
) -> Result<(Option<crate::sprite::DisplayBand>, Option<[u16; 2]>), IniError> {
    let display_layer = if let Some(parent) = primary {
        parent.display_layer
    } else {
        crate::visuals::config::display::parse(fields, source, section)?
    };
    if display_layer.is_some_and(|layer| layer < crate::sprite::DisplayBand::Ground) && writes_depth
    {
        return Err(error(
            source,
            section,
            line,
            "Underground and Surface require non-writing visuals",
        ));
    }
    let air_bands = air_bands(fields, source, section, writes_depth || primary.is_some())?;
    Ok((display_layer, air_bands))
}
