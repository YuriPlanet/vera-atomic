// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::values::*;
use crate::ini::{Fields, IniError};
use crate::ui_canvas::{Anchor, Dock, Flow, Geometry, Length};

fn length(
    fields: &mut Fields,
    source: &str,
    section: &str,
    key: &str,
    at: usize,
) -> Result<Length, IniError> {
    let Some((line, value)) = field(fields, key) else {
        return Ok(Length::Fill);
    };
    if value == "Fill" {
        return Ok(Length::Fill);
    }
    let n = value
        .parse::<u32>()
        .ok()
        .filter(|&n| (1..=65_535).contains(&n))
        .ok_or_else(|| fail(source, section, line.max(at), format!("invalid {key}")))?;
    Ok(Length::Px(n))
}

pub(super) fn parse(
    fields: &mut Fields,
    source: &str,
    section: &str,
    at: usize,
) -> Result<Geometry, IniError> {
    let dock = match value(fields, "Dock", "None").as_str() {
        "None" => Dock::None,
        "Left" => Dock::Left,
        "Right" => Dock::Right,
        "Top" => Dock::Top,
        "Bottom" => Dock::Bottom,
        "Fill" => Dock::Fill,
        _ => return Err(fail(source, section, at, "invalid Dock")),
    };
    let anchor = match value(fields, "Anchor", "TopLeft").as_str() {
        "TopLeft" => Anchor::TopLeft,
        "Top" => Anchor::Top,
        "TopRight" => Anchor::TopRight,
        "Left" => Anchor::Left,
        "Center" => Anchor::Center,
        "Right" => Anchor::Right,
        "BottomLeft" => Anchor::BottomLeft,
        "Bottom" => Anchor::Bottom,
        "BottomRight" => Anchor::BottomRight,
        _ => return Err(fail(source, section, at, "invalid Anchor")),
    };
    let x = integer(fields, source, section, "X", 0i32)?;
    let y = integer(fields, source, section, "Y", 0i32)?;
    let z = integer(fields, source, section, "Z", 0i32)?;
    if [x, y, z]
        .into_iter()
        .any(|n| !(-65_535..=65_535).contains(&n))
    {
        return Err(fail(source, section, at, "coordinate exceeds limit"));
    }
    let width = length(fields, source, section, "W", at)?;
    let height = length(fields, source, section, "H", at)?;
    let flow = match value(fields, "Flow", "None").as_str() {
        "None" => Flow::None,
        "Row" => Flow::Row,
        "Column" => Flow::Column,
        "Grid" => {
            let columns = integer(fields, source, section, "FlowColumns", 0u16)?;
            if !(1..=256).contains(&columns) {
                return Err(fail(source, section, at, "invalid FlowColumns"));
            }
            Flow::Grid { columns }
        }
        _ => return Err(fail(source, section, at, "invalid Flow")),
    };
    let gap = integer(fields, source, section, "Gap", 0u32)?;
    let after_grid_reserve = field(fields, "AfterGridReserve")
        .map(|(line, value)| {
            value
                .parse::<u32>()
                .ok()
                .filter(|v| *v <= 65_535)
                .ok_or_else(|| fail(source, section, line, "invalid AfterGridReserve"))
        })
        .transpose()?;
    let padding = if let Some((line, value)) = field(fields, "Padding") {
        tuple(&value, source, section, line, "Padding")?
    } else {
        [0; 4]
    };
    if gap > 4096 || padding.iter().any(|&v| v > 4096) {
        return Err(fail(source, section, at, "Gap or Padding exceeds limit"));
    }
    Ok(Geometry {
        dock,
        anchor,
        x,
        y,
        width,
        height,
        flow,
        gap,
        padding,
        clip: boolean(fields, source, section, "Clip", true)?,
        floating: boolean(fields, source, section, "Floating", false)?,
        z,
        after_grid: None,
        after_grid_reserve,
    })
}
