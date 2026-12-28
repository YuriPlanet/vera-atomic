// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse resource artwork is keyed by compiled TileResource identity.
use super::{FrameLayout, Remap, ShpDepthMode, VisualDef, VisualKind};
use crate::ini::{Fields, IniError, diagnostic as error, number, required};
use std::collections::{BTreeMap, BTreeSet};

impl super::VisualConfig {
    pub fn resource_definition(&self, resource: u32) -> Option<&VisualDef> {
        let set = self.resources.get(resource as usize)?.as_ref()?;
        self.resource_art.get(set.index([0, 0], 0))
    }
}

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
        "Upright" => ShpDepthMode::Upright,
        _ => {
            return Err(error(
                source,
                section,
                line,
                "DepthMode must be Flat, Ground, Upright or Vertical",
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
        front_arc: None,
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
        palette_style: Default::default(),
        optional: false,
        pickable: false,
        pick_through: true,
        connectivity: None,
        vpl: None,
        voxel_lighting: Default::default(),
        voxel_pose: None,
        anchor,
        center_anchor: false,
        depth_mode,
        depth_only: false,
        writes_depth: match fields
            .remove("WriteDepth")
            .as_ref()
            .map(|(_, v)| v.as_str())
        {
            Some("yes") => true,
            Some("no") => false,
            None => depth_mode != ShpDepthMode::Ground,
            _ => return Err(error(source, section, line, "WriteDepth must be yes or no")),
        },
        display_layer: None,
        air_bands: None,
        slope_depth_bias: 0,
        cliff_depth_bias: 0,
        cliff_depth_height: 4,
        body_half: false,
        depth_bias,
        shadow,
        no_shadow: false,
        shadow_index: 0,
        shadow_scale: None,
        shadow_offset: [0, 0],
        shadow_image: None,
        shadow_frame: 1,
        idle_ticks_max: None,
        idle: FrameLayout {
            start,
            facings: 1,
            facing_stride: frames,
            frames,
            ticks_per_frame: 1,
            facing_offset: 0,
        },
        infantry: None,
        prone_tag: None,
        action_tags: Vec::new(),
        notice_actions: Vec::new(),
        body_turn_per_tick: 0,
        turret_spin_per_tick: 0,
        charge_arcs: Vec::new(),
        vehicle_motion: None,
        impact: None,
        cloak_fade: None,
        state_tint: None,
        light: None,
        flash: None,
        trail: None,
        debris: None,
        moving: None,
        airborne_motion: false,
        pause_opacity: None,
        fire: None,
        inf_death: None,
        inf_death_warheads: BTreeMap::new(),
        remap: Remap::None,
        alpha: None,
        fallback_flash: false,
        fire_pivot: 0,
        link_ports: Box::default(),
        seat: None,
        fire_ports: Vec::new(),
        fire_flh: BTreeMap::new(),
        assist_fire: BTreeSet::new(),
        firing_actions: Vec::new(),
        fire_beam: BTreeSet::new(),
        particle: None,
        smudge: None,
        hide_pending_blueprint: false,
        sink_frames: 0,
        wake: None,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ResourceSet {
    start: usize,
    flat: usize,
    per_slope: usize,
}
impl ResourceSet {
    pub(crate) fn index(&self, [x, y]: [i32; 2], ramp: u8) -> usize {
        let product = i64::from(x) * i64::from(y);
        let (base, count) = if (1..=4).contains(&ramp) && self.per_slope > 0 {
            (
                self.flat + usize::from(ramp - 1) * self.per_slope,
                self.per_slope,
            )
        } else {
            (0, self.flat)
        };
        self.start + base + product.rem_euclid(count as i64) as usize
    }
}

pub(super) fn compile_set(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    name: &str,
    art: &mut Vec<VisualDef>,
) -> Result<ResourceSet, IniError> {
    let list = |text: String| {
        text.split(',')
            .map(|x| x.trim().to_owned())
            .collect::<Vec<_>>()
    };
    let mut images = if let Some((at, value)) = fields.remove("Images") {
        if fields.contains_key("Image") {
            return Err(error(source, section, at, "choose Image or Images"));
        }
        list(value)
    } else {
        vec![required(fields, source, section, line, "Image")?]
    };
    let flat = images.len();
    if let Some((_, value)) = fields.remove("SlopeImages") {
        images.extend(list(value));
    }
    let slopes = images.len() - flat;
    if images.len() > 256 || !slopes.is_multiple_of(4) || images.iter().any(String::is_empty) {
        return Err(error(
            source,
            section,
            line,
            "expected up to 256 nonempty resource images and four equal slope groups",
        ));
    }
    let set = ResourceSet {
        start: art.len(),
        flat,
        per_slope: slopes / 4,
    };
    fields.insert("Image".into(), (line, images[0].clone()));
    let def = compile(fields, source, section, line, name)?;
    art.extend(images.into_iter().map(|image| VisualDef {
        image,
        ..def.clone()
    }));
    Ok(set)
}
