// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compile primary and attached artwork definitions and bind their rules.
use super::animation::{Clips, clips};
use crate::{
    ini::{Fields, IniError, Section, diagnostic as error, number, required},
    visuals::{
        building_depth::Alignment,
        config::{
            CloakFade, Remap, ShpDepthMode, VisualConfig, VisualDef, VisualKind, VisualLayer,
            effects, extended,
        },
    },
};
use engine_schema::{RuleKind, Rules, Symbols};
use std::collections::{BTreeMap, BTreeSet};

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

pub(super) fn compile(
    result: &mut VisualConfig,
    source: &str,
    entry: &mut Section,
    rules: &Rules,
    symbols: &Symbols,
    sequences: &BTreeMap<String, Clips>,
) -> Result<(), IniError> {
    let section = entry.name.as_str();
    let line = entry.line;
    let fields = &mut entry.fields;
    let layer_name = section.strip_prefix("Layer:");
    if layer_name.is_some() {
        super::super::building::validate_replacement(fields, source, section)?;
    }
    let name = if let Some(layer) = layer_name {
        let (name, part) = layer
            .split_once(':')
            .ok_or_else(|| error(source, section, line, "Layer requires template:name"))?;
        if name.is_empty() || part.is_empty() || part.contains(':') {
            return Err(error(
                source,
                section,
                line,
                "Layer requires nonempty template:name",
            ));
        }
        name
    } else {
        section
            .strip_prefix("Visual:")
            .or_else(|| section.strip_prefix("OptionalVisual:"))
            .unwrap()
    };
    let template = symbols
        .template(name)
        .ok_or_else(|| error(source, section, line, format!("unknown template {name}")))?;
    let index = template.0 as usize;
    if result.defs.get(index).is_none() || (layer_name.is_none() && result.defs[index].is_some()) {
        return Err(error(
            source,
            section,
            line,
            "duplicate or invalid template",
        ));
    }
    let primary = layer_name
        .map(|_| {
            result.defs[index].as_ref().ok_or_else(|| {
                error(
                    source,
                    section,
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
        parse().ok_or_else(|| error(source, section, at, "CloakFade requires two distinct phase tags, a positive frame count and Visibility.HiddenTag on the primary template"))
    }).transpose()?;
    let kind = required(fields, source, section, line, "Kind")?;
    let image = required(fields, source, section, line, "Image")?;
    let discovery_line = fields.get("ImageDiscovery").map_or(line, |(at, _)| *at);
    let discovery = super::super::discovery::mode(fields, source, section)?;
    if let Some(mode) = discovery {
        let profile = result.asset_profile.as_ref().ok_or_else(|| {
            error(
                source,
                section,
                discovery_line,
                "ImageDiscovery requires SelectedProfile",
            )
        })?;
        if !profile.supports(mode) {
            return Err(error(
                source,
                section,
                discovery_line,
                "ImageDiscovery requires an Extension in the selected profile",
            ));
        }
    }
    let palette = required(fields, source, section, line, "Palette")?;
    let kind = match kind.as_str() {
        "SHP" => VisualKind::Shp,
        "VXL" => {
            let discover = fields
                .get("VoxelParts")
                .is_some_and(|(_, value)| value == "yes")
                || fields.contains_key("Alternate.Tag");
            let hva = if discover && !fields.contains_key("HVA") {
                super::super::discovery::hva_for_image(&image)
            } else {
                required(fields, source, section, line, "HVA")?
            };
            VisualKind::Vxl { hva }
        }
        _ => {
            return Err(error(source, section, line, "Kind must be SHP or VXL"));
        }
    };
    let vpl = fields
        .remove("VPL")
        .map(|(at, name)| {
            if name.is_empty() {
                return Err(error(source, section, at, "empty VPL"));
            }
            if !matches!(kind, VisualKind::Vxl { .. }) {
                return Err(error(source, section, at, "VPL requires VXL"));
            }
            Ok(name)
        })
        .transpose()?;
    let voxel_lighting = if let Some((at, value)) = fields.remove("VoxelLighting") {
        use crate::visuals::voxel::LightingMode;
        if !matches!(kind, VisualKind::Vxl { .. }) {
            return Err(error(source, section, at, "VoxelLighting requires VXL"));
        }
        let mode = match value.as_str() {
            "Flat" => LightingMode::Flat,
            "Diffuse" => LightingMode::Diffuse,
            "BlinnPhong" => LightingMode::BlinnPhong,
            _ => {
                return Err(error(
                    source,
                    section,
                    at,
                    "VoxelLighting must be Flat, Diffuse or BlinnPhong",
                ));
            }
        };
        if mode != LightingMode::Flat && vpl.is_none() {
            return Err(error(source, section, at, "VoxelLighting requires VPL"));
        }
        mode
    } else {
        Default::default()
    };
    let anchor = fields
        .remove("Anchor")
        .map(|(at, v)| array(source, section, at, "Anchor", &v))
        .transpose()?
        .unwrap_or_else(|| primary.map_or([0, 0], |def| def.anchor));
    if anchor.iter().any(|value| value.unsigned_abs() > 8192) {
        return Err(error(
            source,
            section,
            line,
            "Anchor is outside the supported range",
        ));
    }
    let vxl = matches!(kind, VisualKind::Vxl { .. });
    let voxel_pose = super::super::voxel_pose::compile(
        fields,
        source,
        section,
        line,
        vxl,
        layer_name.is_some(),
    )?;
    if vxl && discovery.is_some() {
        return Err(error(
            source,
            section,
            line,
            "ImageDiscovery requires SHP; VXL parts use VoxelParts",
        ));
    }
    let voxel_parts = super::super::discovery::voxel_parts(
        fields,
        source,
        section,
        symbols,
        layer_name.is_none() && vxl,
    )?;
    let (optional, connectivity) = super::super::connectivity::compile(
        fields,
        source,
        section,
        line,
        layer_name.is_some(),
        vxl,
        &rules.templates()[index].footprint,
    )?;
    let shadow = match fields
        .remove("Shadow")
        .as_ref()
        .map(|(_, value)| value.as_str())
        .unwrap_or("no")
    {
        "yes" => true,
        "no" => false,
        _ => {
            return Err(error(source, section, line, "Shadow must be yes or no"));
        }
    };
    let no_shadow = match fields
        .remove("NoShadow")
        .as_ref()
        .map(|(_, value)| value.as_str())
        .unwrap_or("no")
    {
        "yes" => true,
        "no" => false,
        _ => return Err(error(source, section, line, "NoShadow must be yes or no")),
    };
    let no_shadow = no_shadow || primary.is_some_and(|def| def.no_shadow);
    let shadow = shadow && !no_shadow;
    let shadow_index: u32 = number(fields, source, section, "ShadowIndex", 0)?;
    if shadow_index >= 64 || (!vxl && shadow_index != 0) {
        return Err(error(
            source,
            section,
            line,
            "ShadowIndex requires a VXL section below 64",
        ));
    }
    let shadow_image = fields.remove("ShadowImage").map(|(_, image)| image);
    let shadow_frame: u32 = number(fields, source, section, "ShadowFrame", 1)?;
    if shadow_image.as_ref().is_some_and(|image| image.is_empty())
        || (shadow_image.is_some() && vxl)
    {
        return Err(error(
            source,
            section,
            line,
            "ShadowImage requires a nonempty SHP filename on an SHP visual",
        ));
    }
    let shadow_image = if no_shadow { None } else { shadow_image };
    if layer_name.is_some() && fields.contains_key("BodyTurnPerTick") {
        return Err(error(
            source,
            section,
            line,
            "BodyTurnPerTick requires the primary Visual",
        ));
    }
    let body_turn_per_tick: u16 = number(
        fields,
        source,
        section,
        "BodyTurnPerTick",
        if vxl { 4096 } else { 0 },
    )?;
    if body_turn_per_tick > 32768 {
        return Err(error(
            source,
            section,
            line,
            "BodyTurnPerTick must be 0..=32768",
        ));
    }
    let impact_shake: u8 = number(fields, source, section, "ImpactShake", 0)?;
    if impact_shake > 4 || (impact_shake != 0 && layer_name.is_some()) {
        return Err(error(
            source,
            section,
            line,
            "ImpactShake is 0..=4 on a primary Visual",
        ));
    }
    let depth_field = fields.remove("DepthMode");
    if let Some((at, _)) = &depth_field
        && vxl
    {
        return Err(error(source, section, *at, "DepthMode requires SHP"));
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
                let footprint = &rules.templates()[index].footprint;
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
        None => layer_name.is_none() && matches!(depth_mode, ShpDepthMode::Building(_)),
        Some((_, value)) if value == "yes" && !vxl && layer_name.is_none() => true,
        Some((_, value)) if value == "no" && !vxl && layer_name.is_none() => false,
        Some((at, _)) => {
            return Err(error(
                source,
                section,
                at,
                "BodyHalf must be yes or no on a primary SHP Visual",
            ));
        }
    };
    let depth_bias = super::super::building::depth_bias(fields, source, section, primary, vxl)?;
    let depth_bias = if fields
        .get("Role")
        .is_some_and(|(_, value)| value == "ReplaceBody")
    {
        primary.expect("replacement is a layer").depth_bias
    } else {
        depth_bias
    };
    let animation = if let Some((at, sequence)) = fields.remove("Sequence") {
        if vxl {
            return Err(error(source, section, at, "Sequence requires SHP"));
        }
        if fields
            .keys()
            .any(|key| CLIP_PREFIXES.iter().any(|&prefix| key.starts_with(prefix)))
        {
            return Err(error(
                source,
                section,
                at,
                "Sequence cannot be combined with inline frame layouts",
            ));
        }
        sequences
            .get(&sequence)
            .ok_or_else(|| error(source, section, at, format!("unknown Sequence {sequence}")))?
            .clone()
    } else {
        clips(fields, source, section, line, vxl)?
    };
    if layer_name.is_some() {
        super::super::building::validate_clips(
            fields,
            source,
            section,
            line,
            animation.moving.is_some() || animation.fire.is_some() || animation.infantry.is_some(),
        )?;
    }
    let mut action_tags = Vec::new();
    for (index, name) in crate::visuals::config::infantry::ACTION_NAMES
        .iter()
        .enumerate()
    {
        let key = format!("ActionTag.{name}");
        if let Some((at, tag)) = fields.remove(&key) {
            if animation
                .infantry
                .as_ref()
                .and_then(|sequence| sequence.layout(index as u8))
                .is_none()
            {
                return Err(error(
                    source,
                    section,
                    at,
                    format!("{key} requires its authored action"),
                ));
            }
            let tag = symbols
                .tag(&tag)
                .ok_or_else(|| error(source, section, at, format!("unknown tag {tag}")))?;
            action_tags.push((index as u8, tag));
        }
    }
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
                section,
                at,
                "DeathWarhead requires a primary SHP Visual",
            ));
        }
        let name = key.strip_prefix("DeathWarhead.").unwrap();
        let warhead = symbols
            .iter()
            .find(|symbol| symbol.kind == RuleKind::Warhead && symbol.name == name)
            .ok_or_else(|| error(source, section, at, format!("unknown warhead {name}")))?;
        let layout = sequences
            .get(&sequence)
            .and_then(|clip| clip.inf_death)
            .ok_or_else(|| {
                error(
                    source,
                    section,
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
            return Err(error(source, section, line, "Remap must be None or House"));
        }
    };
    let alpha = fields
        .remove("Alpha")
        .map(|(at, value)| parse_alpha(source, section, at, &value))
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
            .find(|symbol| symbol.kind == RuleKind::WeaponSlot && symbol.name == slot_name)
            .ok_or_else(|| {
                error(
                    source,
                    section,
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
                section,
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
                    return Err(error(source, section, at, "FireBeam must be yes or no"));
                }
            }
        } else {
            fire_flh.insert(slot.id, array(source, section, at, &key, &value)?);
        }
    }
    let particle = effects::particles(fields, source, section, line)?;
    let smudge = effects::smudge(fields, source, section, line)?;
    let state_tint = extended::state_tint(fields, source, section, line, symbols)?;
    let light = extended::light(fields, source, section, line)?;
    let debris = extended::debris(fields, source, section, line, symbols)?;
    if layer_name.is_some() && (state_tint.is_some() || light.is_some() || debris.is_some()) {
        return Err(error(
            source,
            section,
            line,
            "Tint, Light and Debris require the primary Visual",
        ));
    }
    let primary_flag = |fields: &mut Fields, key: &str, default: bool| -> Result<bool, IniError> {
        match fields.remove(key) {
            None => Ok(default),
            Some((_, value)) if value == "yes" => Ok(true),
            Some((_, value)) if value == "no" => Ok(false),
            Some((at, _)) => Err(error(
                source,
                section,
                at,
                format!("{key} must be yes or no"),
            )),
        }
    };
    let (pickable, pick_through) = if layer_name.is_none() {
        (
            primary_flag(fields, "Pickable", true)?,
            primary_flag(fields, "PickThrough", false)?,
        )
    } else {
        (true, false)
    };
    let visual = VisualDef {
        y_sort: 0,
        template_id: template.0,
        template_name: name.into(),
        kind,
        image,
        discovery,
        voxel_parts,
        palette,
        optional,
        pickable,
        pick_through,
        connectivity,
        vpl,
        voxel_lighting,
        voxel_pose,
        anchor,
        depth_mode,
        body_half,
        depth_bias,
        shadow,
        no_shadow,
        shadow_index,
        shadow_image,
        shadow_frame,
        idle: animation.idle,
        infantry: animation.infantry,
        action_tags,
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
    if let Some(layer_name) = layer_name {
        if visual.alpha.is_some() || !visual.fire_flh.is_empty() || !visual.fire_beam.is_empty() {
            return Err(error(
                source,
                section,
                line,
                "Layer inherits Alpha and cannot define FireFLH or FireBeam",
            ));
        }
        if visual.inf_death.is_some() || visual.particle.is_some() || visual.smudge.is_some() {
            return Err(error(
                source,
                section,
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
                    section,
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
                    section,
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
                    section,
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
                return Err(error(source, section, line, "Pickable must be yes or no"));
            }
        };
        let state = super::super::building::compile(fields, source, section, line, rules, symbols)?;
        super::super::building::check_limit(source, section, line, result.layers[index].len() + 1)?;
        let layer = VisualLayer {
            name: layer_name
                .split_once(':')
                .expect("validated layer section")
                .1
                .to_owned(),
            visual,
            state,
            behind,
            turret_facing,
            show_blueprint,
            pickable,
            recoil: effects::recoil(fields, source, section)?,
        };
        super::super::building::validate_sync_facing(
            source,
            section,
            line,
            primary.expect("layer has a primary"),
            &result.layers[index],
            &layer,
        )?;
        result.layers[index].push(layer);
    } else {
        result.defs[index] = Some(visual);
    }
    Ok(())
}
