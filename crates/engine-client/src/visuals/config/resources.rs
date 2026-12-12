// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse resource artwork is keyed by compiled TileResource identity.
use super::{FrameLayout, Remap, ShpDepthMode, VisualDef, VisualKind};
use crate::ini::{Fields, IniError, diagnostic as error, number, required};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn compile(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    name: &str,
) -> Result<VisualDef, IniError> {
    let image = required(fields, source, section, line, "Image")?;
    let palette = required(fields, source, section, line, "Palette")?;
    let shadow = match fields
        .remove("Shadow")
        .as_ref()
        .map(|(_, value)| value.as_str())
        .unwrap_or("no")
    {
        "yes" => true,
        "no" => false,
        _ => return Err(error(source, section, line, "Shadow must be yes or no")),
    };
    let start: u32 = number(fields, source, section, "Start", 0)?;
    let frames: u32 = number(fields, source, section, "Frames", 1)?;
    let depth_bias: i32 = number(fields, source, section, "DepthBias", 12)?;
    if depth_bias.unsigned_abs() > 8192 {
        return Err(error(
            source,
            section,
            line,
            "DepthBias is outside the supported range",
        ));
    }
    let depth_mode = match fields
        .remove("DepthMode")
        .as_ref()
        .map(|(_, v)| v.as_str())
        .unwrap_or("Flat")
    {
        "Flat" => ShpDepthMode::Flat,
        "Ground" => ShpDepthMode::Ground,
        "Vertical" => ShpDepthMode::Vertical,
        _ => {
            return Err(error(
                source,
                section,
                line,
                "DepthMode must be Flat, Ground or Vertical",
            ));
        }
    };
    if frames == 0 || start.checked_add(frames - 1).is_none() {
        return Err(error(
            source,
            section,
            line,
            "resource frames must be positive and in range",
        ));
    }
    let anchor = fields
        .remove("Anchor")
        .map(|(at, value)| {
            let vals: Vec<i32> = value
                .split(',')
                .map(|v| v.trim().parse::<i32>())
                .collect::<Result<_, _>>()
                .map_err(|_| error(source, section, at, "Anchor requires two pixel offsets"))?;
            if vals.len() != 2 || vals.iter().any(|v| v.unsigned_abs() > 8192) {
                return Err(error(
                    source,
                    section,
                    at,
                    "Anchor requires two pixel offsets",
                ));
            }
            Ok([vals[0], vals[1]])
        })
        .transpose()?
        .unwrap_or([0, 0]);
    Ok(VisualDef {
        factory_exit: None,
        dock_motion: None,
        // Ground decals test terrain and structures, then yield to every
        // mobile sprite, including those straddling a neighbouring cell.
        y_sort: if depth_mode == ShpDepthMode::Ground {
            i32::MIN
        } else {
            0
        },
        template_id: 0,
        template_name: name.to_owned(),
        kind: VisualKind::Shp,
        image,
        discovery: None,
        voxel_parts: Default::default(),
        palette,
        optional: false,
        pickable: false,
        pick_through: true,
        connectivity: None,
        vpl: None,
        voxel_lighting: Default::default(),
        voxel_pose: None,
        anchor,
        depth_mode,
        writes_depth: depth_mode != ShpDepthMode::Ground,
        slope_depth_bias: 0,
        cliff_depth_bias: 0,
        cliff_depth_height: 4,
        body_half: false,
        depth_bias,
        shadow,
        no_shadow: false,
        shadow_index: 0,
        shadow_offset: [0, 0],
        shadow_image: None,
        shadow_frame: 1,
        idle: FrameLayout {
            start,
            facings: 1,
            facing_stride: frames,
            frames,
            ticks_per_frame: 1,
            facing_offset: 0,
        },
        infantry: None,
        action_tags: Vec::new(),
        body_turn_per_tick: 0,
        vehicle_motion: None,
        impact_shake: 0,
        cloak_fade: None,
        state_tint: None,
        light: None,
        flash: None,
        trail: None,
        debris: None,
        moving: None,
        fire: None,
        inf_death: None,
        inf_death_warheads: BTreeMap::new(),
        remap: Remap::None,
        alpha: None,
        fire_pivot: 0,
        fire_flh: BTreeMap::new(),
        fire_beam: BTreeSet::new(),
        particle: None,
        smudge: None,
        hide_pending_blueprint: false,
    })
}
