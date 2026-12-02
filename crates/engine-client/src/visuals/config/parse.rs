// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compile visual parameters against the current typed rules.
use super::{FrameLayout, Remap, ShpDepthMode, VisualConfig, VisualDef, VisualKind, VisualLayer};
use crate::ini::{self, Fields, IniError, Section, diagnostic as error, number, required};
use engine_assets::pal_file::Color;
use engine_schema::{RuleKind, Rules, Symbols};
use std::collections::{BTreeMap, BTreeSet};

const MAX_CONFIG_BYTES: usize = 1024 * 1024;
const Q32: f64 = 4_294_967_296.0;

fn array<const N: usize>(
    source: &str,
    section: &str,
    line: usize,
    key: &str,
    text: &str,
) -> Result<[i32; N], IniError> {
    let v = text
        .split(',')
        .map(|s| s.trim().parse::<i32>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| error(source, section, line, format!("invalid {key}")))?;
    v.try_into().map_err(|_| {
        error(
            source,
            section,
            line,
            format!("{key} requires {N} integers"),
        )
    })
}
fn parse_alpha(source: &str, section: &str, line: usize, value: &str) -> Result<f32, IniError> {
    let (v, scale) = value.strip_suffix('%').map_or((value, 1.0), |v| (v, 0.01));
    let alpha = v
        .trim()
        .parse::<f32>()
        .map_err(|_| error(source, section, line, "invalid Alpha"))?
        * scale;
    if !alpha.is_finite() || !(0.0..=1.0).contains(&alpha) {
        return Err(error(
            source,
            section,
            line,
            "Alpha must be between 0 and 1",
        ));
    }
    Ok(alpha)
}
fn layout(
    fields: &mut Fields,
    source: &str,
    section: &str,
    section_line: usize,
    prefix: &str,
    inherited: Option<FrameLayout>,
    vxl: bool,
) -> Result<FrameLayout, IniError> {
    let d = inherited.unwrap_or(FrameLayout {
        start: 0,
        facings: 1,
        facing_stride: 1,
        frames: 1,
        ticks_per_frame: 1,
        facing_offset: 0,
    });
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

impl VisualConfig {
    /// Compile visual definitions without changing the simulation rules or symbols.
    pub fn compile(
        source: &str,
        text: &str,
        rules: &Rules,
        symbols: &Symbols,
    ) -> Result<Self, IniError> {
        if text.len() > MAX_CONFIG_BYTES {
            return Err(error(source, "", 0, "visual INI exceeds size limit"));
        }
        let mut sections = ini::sections(source, text, usize::MAX)?;
        sections.sort_unstable_by(|left, right| left.name.cmp(&right.name));
        let mut result = Self {
            defs: vec![None; rules.templates().len()],
            layers: vec![Vec::new(); rules.templates().len()],
            rules_alpha: rules
                .templates()
                .iter()
                .map(|entity| entity.alpha.map(|alpha| (alpha as f64 / Q32) as f32))
                .collect(),
            houses: [None; 32],
        };
        for Section {
            name: section,
            line,
            mut fields,
        } in sections
        {
            if let Some(id) = section.strip_prefix("House:") {
                let house: usize = id
                    .parse()
                    .map_err(|_| error(source, &section, line, "invalid House ID"))?;
                if house >= 32 {
                    return Err(error(source, &section, line, "House ID must be 0..31"));
                }
                if result.houses[house].is_some() {
                    return Err(error(source, &section, line, "duplicate House ID"));
                }
                let colors = required(&mut fields, source, &section, line, "Colors")?;
                let parsed = colors
                    .split(',')
                    .map(|value| {
                        let hex = value.trim().strip_prefix('#').unwrap_or(value.trim());
                        if hex.len() != 6 || !hex.is_ascii() {
                            return None;
                        }
                        let rgb = u32::from_str_radix(hex, 16).ok()?;
                        Some(Color::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8))
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| {
                        error(source, &section, line, "Colors requires 16 RGB hex colors")
                    })?;
                result.houses[house] = Some(parsed.try_into().map_err(|_| {
                    error(source, &section, line, "Colors requires 16 RGB hex colors")
                })?);
            } else if section.starts_with("Visual:") || section.starts_with("Layer:") {
                let layer_name = section.strip_prefix("Layer:");
                let name = if let Some(layer) = layer_name {
                    let (name, part) = layer.split_once(':').ok_or_else(|| {
                        error(source, &section, line, "Layer requires template:name")
                    })?;
                    if name.is_empty() || part.is_empty() || part.contains(':') {
                        return Err(error(
                            source,
                            &section,
                            line,
                            "Layer requires nonempty template:name",
                        ));
                    }
                    name
                } else {
                    section.strip_prefix("Visual:").unwrap()
                };
                let template = symbols.template(name).ok_or_else(|| {
                    error(source, &section, line, format!("unknown template {name}"))
                })?;
                let index = template.0 as usize;
                if result.defs.get(index).is_none()
                    || (layer_name.is_none() && result.defs[index].is_some())
                {
                    return Err(error(
                        source,
                        &section,
                        line,
                        "duplicate or invalid template",
                    ));
                }
                let kind = required(&mut fields, source, &section, line, "Kind")?;
                let image = required(&mut fields, source, &section, line, "Image")?;
                let palette = required(&mut fields, source, &section, line, "Palette")?;
                let kind = match kind.as_str() {
                    "SHP" => VisualKind::Shp,
                    "VXL" => VisualKind::Vxl {
                        hva: required(&mut fields, source, &section, line, "HVA")?,
                    },
                    _ => {
                        return Err(error(source, &section, line, "Kind must be SHP or VXL"));
                    }
                };
                let vpl = fields
                    .remove("VPL")
                    .map(|(at, name)| {
                        if name.is_empty() {
                            return Err(error(source, &section, at, "empty VPL"));
                        }
                        if !matches!(kind, VisualKind::Vxl { .. }) {
                            return Err(error(source, &section, at, "VPL requires VXL"));
                        }
                        Ok(name)
                    })
                    .transpose()?;
                let anchor = fields
                    .remove("Anchor")
                    .map(|(at, v)| array(source, &section, at, "Anchor", &v))
                    .transpose()?
                    .unwrap_or([0, 0]);
                if anchor.iter().any(|value| value.unsigned_abs() > 8192) {
                    return Err(error(
                        source,
                        &section,
                        line,
                        "Anchor is outside the supported range",
                    ));
                }
                let defaults = FrameLayout {
                    start: 0,
                    facings: if matches!(kind, VisualKind::Vxl { .. }) {
                        32
                    } else {
                        1
                    },
                    facing_stride: 1,
                    frames: 1,
                    ticks_per_frame: 1,
                    facing_offset: 0,
                };
                let vxl = matches!(kind, VisualKind::Vxl { .. });
                let depth_field = fields.remove("DepthMode");
                let bias_field = fields.remove("DepthBias");
                if vxl && (depth_field.is_some() || bias_field.is_some()) {
                    return Err(error(
                        source,
                        &section,
                        line,
                        "DepthMode and DepthBias require SHP",
                    ));
                }
                let (depth_line, depth_text) = depth_field
                    .as_ref()
                    .map_or((line, "Vertical"), |(at, value)| (*at, value.as_str()));
                let depth_mode = match depth_text {
                    "Vertical" => ShpDepthMode::Vertical,
                    "Flat" => ShpDepthMode::Flat,
                    "Ground" => ShpDepthMode::Ground,
                    _ => {
                        return Err(error(
                            source,
                            &section,
                            depth_line,
                            "DepthMode must be Vertical, Flat or Ground",
                        ));
                    }
                };
                let depth_bias = bias_field
                    .as_ref()
                    .map(|(at, value)| {
                        value.parse::<i32>().map_err(|_| {
                            error(source, &section, *at, "DepthBias must be a signed integer")
                        })
                    })
                    .transpose()?
                    .unwrap_or(0);
                if depth_bias.unsigned_abs() > 8192 {
                    return Err(error(
                        source,
                        &section,
                        bias_field.as_ref().map_or(line, |(at, _)| *at),
                        "DepthBias is outside the supported range",
                    ));
                }
                if vxl && (fields.contains_key("Idle.Stride") || fields.contains_key("Fire.Stride"))
                {
                    return Err(error(
                        source,
                        &section,
                        line,
                        "VXL does not use facing frame stride",
                    ));
                }
                let idle = layout(
                    &mut fields,
                    source,
                    &section,
                    line,
                    "Idle.",
                    Some(defaults),
                    vxl,
                )?;
                let fire = if fields.keys().any(|key| key.starts_with("Fire.")) {
                    Some(layout(
                        &mut fields,
                        source,
                        &section,
                        line,
                        "Fire.",
                        Some(idle),
                        vxl,
                    )?)
                } else {
                    None
                };
                let remap = match fields
                    .remove("Remap")
                    .as_ref()
                    .map(|(_, value)| value.as_str())
                    .unwrap_or("None")
                {
                    "None" => Remap::None,
                    "House" => Remap::House,
                    _ => {
                        return Err(error(source, &section, line, "Remap must be None or House"));
                    }
                };
                let alpha = fields
                    .remove("Alpha")
                    .map(|(at, value)| parse_alpha(source, &section, at, &value))
                    .transpose()?;
                let mut fire_flh = BTreeMap::new();
                let mut fire_beam = BTreeSet::new();
                let keys: Vec<_> = fields
                    .keys()
                    .filter(|key| key.starts_with("FireFLH.") || key.starts_with("FireBeam."))
                    .cloned()
                    .collect();
                for key in keys {
                    let (at, value) = fields.remove(&key).unwrap();
                    let (is_beam, slot_name) = if let Some(name) = key.strip_prefix("FireBeam.") {
                        (true, name)
                    } else {
                        (false, key.strip_prefix("FireFLH.").unwrap())
                    };
                    let slot = symbols
                        .iter()
                        .find(|symbol| {
                            symbol.kind == RuleKind::WeaponSlot && symbol.name == slot_name
                        })
                        .ok_or_else(|| {
                            error(
                                source,
                                &section,
                                at,
                                format!("unknown weapon slot {slot_name}"),
                            )
                        })?;
                    if !rules.templates()[index]
                        .weapon_slots
                        .iter()
                        .any(|weapon| weapon.0 == slot.id)
                    {
                        return Err(error(
                            source,
                            &section,
                            at,
                            format!("weapon slot {slot_name} is not mounted"),
                        ));
                    }
                    if is_beam {
                        match value.as_str() {
                            "yes" => {
                                fire_beam.insert(slot.id);
                            }
                            "no" => {}
                            _ => {
                                return Err(error(
                                    source,
                                    &section,
                                    at,
                                    "FireBeam must be yes or no",
                                ));
                            }
                        }
                    } else {
                        fire_flh.insert(slot.id, array(source, &section, at, &key, &value)?);
                    }
                }
                let visual = VisualDef {
                    template_id: template.0,
                    template_name: name.into(),
                    kind,
                    image,
                    palette,
                    vpl,
                    anchor,
                    depth_mode,
                    depth_bias,
                    idle,
                    fire,
                    remap,
                    alpha,
                    fire_flh,
                    fire_beam,
                };
                if layer_name.is_some() {
                    if visual.alpha.is_some()
                        || !visual.fire_flh.is_empty()
                        || !visual.fire_beam.is_empty()
                    {
                        return Err(error(
                            source,
                            &section,
                            line,
                            "Layer inherits Alpha and cannot define FireFLH or FireBeam",
                        ));
                    }
                    let behind = match fields
                        .remove("Order")
                        .as_ref()
                        .map(|(_, v)| v.as_str())
                        .unwrap_or("Above")
                    {
                        "Behind" => true,
                        "Above" => false,
                        _ => {
                            return Err(error(
                                source,
                                &section,
                                line,
                                "Order must be Behind or Above",
                            ));
                        }
                    };
                    let turret_facing = match fields
                        .remove("Facing")
                        .as_ref()
                        .map(|(_, v)| v.as_str())
                        .unwrap_or("Body")
                    {
                        "Body" => false,
                        "Turret" => true,
                        _ => {
                            return Err(error(
                                source,
                                &section,
                                line,
                                "Facing must be Body or Turret",
                            ));
                        }
                    };
                    let show_blueprint = match fields
                        .remove("Blueprint")
                        .as_ref()
                        .map(|(_, v)| v.as_str())
                        .unwrap_or("Hide")
                    {
                        "Show" => true,
                        "Hide" => false,
                        _ => {
                            return Err(error(
                                source,
                                &section,
                                line,
                                "Blueprint must be Show or Hide",
                            ));
                        }
                    };
                    let pickable = match fields
                        .remove("Pickable")
                        .as_ref()
                        .map(|(_, v)| v.as_str())
                        .unwrap_or("no")
                    {
                        "yes" => true,
                        "no" => false,
                        _ => {
                            return Err(error(
                                source,
                                &section,
                                line,
                                "Pickable must be yes or no",
                            ));
                        }
                    };
                    if result.layers[index].len() >= 8 {
                        return Err(error(
                            source,
                            &section,
                            line,
                            "maximum eight layers per template",
                        ));
                    }
                    result.layers[index].push(VisualLayer {
                        visual,
                        behind,
                        turret_facing,
                        show_blueprint,
                        pickable,
                    });
                } else {
                    result.defs[index] = Some(visual);
                }
            } else {
                return Err(error(
                    source,
                    &section,
                    line,
                    "expected Visual:template, Layer:template:name or House:id",
                ));
            }
            if let Some((key, (at, _))) = fields.into_iter().next() {
                return Err(error(source, &section, at, format!("unknown field {key}")));
            }
        }
        if result
            .layers
            .iter()
            .enumerate()
            .any(|(index, layers)| !layers.is_empty() && result.defs[index].is_none())
        {
            return Err(error(
                source,
                "Layer",
                0,
                "layer requires a Visual for the same template",
            ));
        }
        Ok(result)
    }
}
