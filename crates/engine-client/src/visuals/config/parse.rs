// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compile visual parameters against the current typed rules.
use super::{
    CloakFade, FrameLayout, Remap, ShpDepthMode, VisualConfig, VisualDef, VisualKind, VisualLayer,
    effects, extended,
};
use crate::ini::{self, Fields, IniError, Section, diagnostic as error, number, required};
use crate::visuals::building_depth::Alignment;
use engine_assets::pal_file::Color;
use engine_schema::{RuleKind, Rules, Symbols};
use std::collections::{BTreeMap, BTreeSet};

const MAX_CONFIG_BYTES: usize = 1024 * 1024;
const Q32: f64 = 4_294_967_296.0;
const MAX_DEPTH_OFFSET: u32 = 256;
const CLIP_PREFIXES: [&str; 4] = ["Idle.", "Move.", "Fire.", "InfDeath."];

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
struct Clips {
    idle: FrameLayout,
    moving: Option<FrameLayout>,
    fire: Option<FrameLayout>,
    inf_death: Option<FrameLayout>,
}

fn clips(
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

fn depth_bias(
    fields: &mut Fields,
    source: &str,
    section: &str,
    parent: Option<&VisualDef>,
    vxl: bool,
) -> Result<i32, IniError> {
    let absolute = fields.remove("DepthBias");
    let relative = fields.remove("DepthOffset");
    let (key, (at, text)) = match (absolute, relative) {
        (None, None) => return Ok(0),
        (Some(_), Some((at, _))) => {
            return Err(error(
                source,
                section,
                at,
                "DepthOffset cannot be combined with DepthBias",
            ));
        }
        (Some(value), None) => ("DepthBias", value),
        (None, Some(value)) => ("DepthOffset", value),
    };
    if vxl {
        return Err(error(source, section, at, format!("{key} requires SHP")));
    }
    let value = text.parse::<i32>().map_err(|_| {
        error(
            source,
            section,
            at,
            format!("{key} must be a signed integer"),
        )
    })?;
    let bias = if key == "DepthOffset" {
        let parent =
            parent.ok_or_else(|| error(source, section, at, "DepthOffset requires a Layer"))?;
        if value.unsigned_abs() > MAX_DEPTH_OFFSET {
            return Err(error(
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
        return Err(error(
            source,
            section,
            at,
            "resolved depth bias is outside the supported range",
        ));
    }
    Ok(bias)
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
        let rank = |name: &str| {
            if name.starts_with("Sequence:") {
                0
            } else {
                1 + u8::from(name.starts_with("Layer:"))
            }
        };
        sections.sort_unstable_by(|left, right| {
            (rank(&left.name), &left.name).cmp(&(rank(&right.name), &right.name))
        });
        let mut sequences = BTreeMap::new();
        let mut result = Self {
            defs: vec![None; rules.templates().len()],
            extended_effects: vec![None; rules.templates().len()],
            layers: vec![Vec::new(); rules.templates().len()],
            resources: vec![None; rules.tile_resources.len()],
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
            if let Some(name) = section.strip_prefix("Sequence:") {
                if name.is_empty() || name.contains(':') {
                    return Err(error(source, &section, line, "Sequence requires a name"));
                }
                let sequence = clips(&mut fields, source, &section, line, false)?;
                sequences.insert(name.to_owned(), sequence);
            } else if let Some(name) = section.strip_prefix("ResourceVisual:") {
                let id = symbols
                    .iter()
                    .find(|s| s.kind == RuleKind::TileResource && s.name == name)
                    .ok_or_else(|| {
                        error(
                            source,
                            &section,
                            line,
                            format!("unknown tile resource {name}"),
                        )
                    })?
                    .id as usize;
                if result.resources.get(id).is_none_or(Option::is_some) {
                    return Err(error(
                        source,
                        &section,
                        line,
                        "duplicate or invalid resource",
                    ));
                }
                result.resources[id] = Some(super::resources::compile(
                    &mut fields,
                    source,
                    &section,
                    line,
                    name,
                )?);
            } else if let Some(name) = section.strip_prefix("VisualEffects:") {
                let template = symbols.template(name).ok_or_else(|| {
                    error(source, &section, line, "unknown VisualEffects template")
                })?;
                let tint = extended::state_tint(&mut fields, source, &section, line, symbols)?;
                let light = extended::light(&mut fields, source, &section, line)?;
                let debris = extended::debris(&mut fields, source, &section, line, symbols)?;
                if tint.is_none() && light.is_none() && debris.is_none() {
                    return Err(error(
                        source,
                        &section,
                        line,
                        "VisualEffects requires at least one effect",
                    ));
                }
                result.extended_effects[template.0 as usize] = Some(extended::ExtendedVisual {
                    tint,
                    light,
                    debris,
                });
            } else if let Some(id) = section.strip_prefix("House:") {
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
                        let [r, g, b] = effects::rgb_hex(value.trim())?;
                        Some(Color::rgb(r, g, b))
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
                let primary = layer_name
                    .map(|_| {
                        result.defs[index].as_ref().ok_or_else(|| {
                            error(
                                source,
                                &section,
                                line,
                                "layer requires a Visual for the same template",
                            )
                        })
                    })
                    .transpose()?;
                let cloak_fade = fields.remove("CloakFade").map(|(at, value)| {
                    let parse = || {
                        let [out, reveal, frames]: [&str; 3] = value.split(',').map(str::trim).collect::<Vec<_>>().try_into().ok()?;
                        let out_tag = symbols.tag(out)?;
                        let in_tag = symbols.tag(reveal)?;
                        let hidden_tag = rules.templates().get(index)?.visibility_hidden_tag?;
                        let frames = frames.parse::<u16>().ok()?;
                        (layer_name.is_none() && out_tag != in_tag && out_tag != hidden_tag && in_tag != hidden_tag && frames > 0)
                            .then_some(CloakFade { out_tag, in_tag, hidden_tag, frames })
                    };
                    parse().ok_or_else(|| error(source, &section, at, "CloakFade requires two distinct phase tags, a positive frame count and Visibility.HiddenTag on the primary template"))
                }).transpose()?;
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
                    .unwrap_or_else(|| primary.map_or([0, 0], |def| def.anchor));
                if anchor.iter().any(|value| value.unsigned_abs() > 8192) {
                    return Err(error(
                        source,
                        &section,
                        line,
                        "Anchor is outside the supported range",
                    ));
                }
                let vxl = matches!(kind, VisualKind::Vxl { .. });
                let shadow = match fields
                    .remove("Shadow")
                    .as_ref()
                    .map(|(_, value)| value.as_str())
                    .unwrap_or("no")
                {
                    "yes" if !vxl => true,
                    "no" => false,
                    _ => {
                        return Err(error(
                            source,
                            &section,
                            line,
                            "Shadow must be yes or no and requires SHP",
                        ));
                    }
                };
                if layer_name.is_some() && fields.contains_key("BodyTurnPerTick") {
                    return Err(error(
                        source,
                        &section,
                        line,
                        "BodyTurnPerTick requires the primary Visual",
                    ));
                }
                let body_turn_per_tick: u16 = number(
                    &mut fields,
                    source,
                    &section,
                    "BodyTurnPerTick",
                    if vxl { 4096 } else { 0 },
                )?;
                if body_turn_per_tick > 32768 {
                    return Err(error(
                        source,
                        &section,
                        line,
                        "BodyTurnPerTick must be 0..=32768",
                    ));
                }
                let impact_shake: u8 = number(&mut fields, source, &section, "ImpactShake", 0)?;
                if impact_shake > 4 || (impact_shake != 0 && layer_name.is_some()) {
                    return Err(error(
                        source,
                        &section,
                        line,
                        "ImpactShake is 0..=4 on a primary Visual",
                    ));
                }
                let depth_field = fields.remove("DepthMode");
                if let Some((at, _)) = &depth_field
                    && vxl
                {
                    return Err(error(source, &section, *at, "DepthMode requires SHP"));
                }
                let (depth_line, depth_text) = depth_field
                    .as_ref()
                    .map_or((line, "Vertical"), |(at, value)| (*at, value.as_str()));
                let point_move = fields.remove("ZShapePointMove");
                if let Some((at, _)) = &point_move
                    && (depth_text != "Building" || layer_name.is_some())
                {
                    return Err(error(
                        source,
                        &section,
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
                                    &section,
                                    depth_line,
                                    "Building depth on a layer requires Building depth on its primary Visual",
                                ));
                            };
                            alignment
                        } else {
                            let footprint = &rules.templates()[index].footprint;
                            if footprint.is_empty() {
                                return Err(error(
                                    source,
                                    &section,
                                    depth_line,
                                    "Building depth requires a Footprint on the entity",
                                ));
                            }
                            Alignment {
                                far_cell: footprint
                                    .iter()
                                    .fold([0, 0], |[x, y], &(dx, dy)| [x.max(dx), y.max(dy)]),
                                point_move: point_move
                                    .map(|(at, value)| {
                                        array(source, &section, at, "ZShapePointMove", &value)
                                    })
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
                                &section,
                                depth_line,
                                "ZShapePointMove is outside the supported range",
                            ));
                        }
                        ShpDepthMode::Building(alignment)
                    }
                    _ => {
                        return Err(error(
                            source,
                            &section,
                            depth_line,
                            "DepthMode must be Vertical, Flat, Ground or Building",
                        ));
                    }
                };
                let depth_bias = depth_bias(&mut fields, source, &section, primary, vxl)?;
                let animation = if let Some((at, sequence)) = fields.remove("Sequence") {
                    if vxl {
                        return Err(error(source, &section, at, "Sequence requires SHP"));
                    }
                    if fields
                        .keys()
                        .any(|key| CLIP_PREFIXES.iter().any(|&prefix| key.starts_with(prefix)))
                    {
                        return Err(error(
                            source,
                            &section,
                            at,
                            "Sequence cannot be combined with inline frame layouts",
                        ));
                    }
                    *sequences.get(&sequence).ok_or_else(|| {
                        error(source, &section, at, format!("unknown Sequence {sequence}"))
                    })?
                } else {
                    clips(&mut fields, source, &section, line, vxl)?
                };
                let mut inf_death_warheads = BTreeMap::new();
                let death_keys: Vec<_> = fields
                    .keys()
                    .filter(|key| key.starts_with("DeathWarhead."))
                    .cloned()
                    .collect();
                for key in death_keys {
                    let (at, sequence) = fields.remove(&key).unwrap();
                    if vxl || layer_name.is_some() {
                        return Err(error(
                            source,
                            &section,
                            at,
                            "DeathWarhead requires a primary SHP Visual",
                        ));
                    }
                    let name = key.strip_prefix("DeathWarhead.").unwrap();
                    let warhead = symbols
                        .iter()
                        .find(|symbol| symbol.kind == RuleKind::Warhead && symbol.name == name)
                        .ok_or_else(|| {
                            error(source, &section, at, format!("unknown warhead {name}"))
                        })?;
                    let layout = sequences
                        .get(&sequence)
                        .and_then(|clip| clip.inf_death)
                        .ok_or_else(|| {
                            error(
                                source,
                                &section,
                                at,
                                format!("Sequence {sequence} has no InfDeath layout"),
                            )
                        })?;
                    inf_death_warheads.insert(warhead.id, layout);
                }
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
                let particle = effects::particles(&mut fields, source, &section, line)?;
                let smudge = effects::smudge(&mut fields, source, &section, line)?;
                let state_tint =
                    extended::state_tint(&mut fields, source, &section, line, symbols)?;
                let light = extended::light(&mut fields, source, &section, line)?;
                let debris = extended::debris(&mut fields, source, &section, line, symbols)?;
                if layer_name.is_some()
                    && (state_tint.is_some() || light.is_some() || debris.is_some())
                {
                    return Err(error(
                        source,
                        &section,
                        line,
                        "Tint, Light and Debris require the primary Visual",
                    ));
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
                    shadow,
                    idle: animation.idle,
                    body_turn_per_tick,
                    impact_shake,
                    cloak_fade,
                    state_tint,
                    light,
                    debris,
                    moving: animation.moving,
                    fire: animation.fire,
                    inf_death: animation.inf_death,
                    inf_death_warheads,
                    remap,
                    alpha,
                    fire_flh,
                    fire_beam,
                    particle,
                    smudge,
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
                    if visual.inf_death.is_some()
                        || visual.particle.is_some()
                        || visual.smudge.is_some()
                    {
                        return Err(error(
                            source,
                            &section,
                            line,
                            "InfDeath, Particle and Smudge require the primary Visual",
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
                        recoil: effects::recoil(&mut fields, source, &section)?,
                    });
                } else {
                    result.defs[index] = Some(visual);
                }
            } else {
                return Err(error(
                    source,
                    &section,
                    line,
                    "expected Visual:template, Layer:template:name, Sequence:name or House:id",
                ));
            }
            if let Some((key, (at, _))) = fields.into_iter().next() {
                return Err(error(source, &section, at, format!("unknown field {key}")));
            }
        }
        for definition in result.defs.iter().flatten() {
            if let Some(debris) = definition.debris {
                let valid = result.definition(debris.template).is_some_and(|def| {
                    matches!(&def.kind, VisualKind::Vxl { .. }) && def.remap == Remap::None
                });
                if !valid {
                    return Err(error(
                        source,
                        &format!("Visual:{}", definition.template_name),
                        0,
                        "Debris.Visual requires a configured VXL primary visual without House remap",
                    ));
                }
            }
        }
        for (id, effect) in result
            .extended_effects
            .iter()
            .enumerate()
            .filter_map(|(id, effect)| effect.map(|effect| (id, effect)))
        {
            if let Some(def) = result.defs[id].as_ref()
                && ((effect.tint.is_some() && def.state_tint.is_some())
                    || (effect.light.is_some() && def.light.is_some())
                    || (effect.debris.is_some() && def.debris.is_some()))
            {
                return Err(error(
                    source,
                    "VisualEffects",
                    0,
                    "duplicate effect between VisualEffects and Visual",
                ));
            }
            if let Some(debris) = effect.debris {
                let valid = result.definition(debris.template).is_some_and(|def| {
                    matches!(&def.kind, VisualKind::Vxl { .. }) && def.remap == Remap::None
                });
                if !valid {
                    return Err(error(
                        source,
                        "VisualEffects",
                        0,
                        "Debris.Visual requires a configured VXL primary visual without House remap",
                    ));
                }
            }
        }
        Ok(result)
    }
}
