// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compile primary and attached artwork definitions and bind their rules.
mod bindings;
mod depth;
mod motion;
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
    let shadow_offset = if let Some((at, value)) = fields.remove("ShadowOffset") {
        let offset: [i32; 2] = array(source, section, at, "ShadowOffset", &value)?;
        if !vxl || offset.iter().any(|v| v.unsigned_abs() > 256) {
            return Err(error(
                source,
                section,
                at,
                "ShadowOffset requires a VXL and pixel offsets within +/-256",
            ));
        }
        offset
    } else {
        [0, 0]
    };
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
    let vehicle_motion = super::super::vehicle_motion::compile(
        fields,
        source,
        section,
        line,
        vxl && layer_name.is_none(),
    )?;
    let impact_shake: u8 = number(fields, source, section, "ImpactShake", 0)?;
    if impact_shake > 4 || (impact_shake != 0 && layer_name.is_some()) {
        return Err(error(
            source,
            section,
            line,
            "ImpactShake is 0..=4 on a primary Visual",
        ));
    }
    let (depth_mode, body_half, depth_bias) = depth::compile(
        fields,
        depth::Input {
            source,
            section,
            line,
            vxl,
            primary,
            footprint: &rules.templates()[index].footprint,
            is_layer: layer_name.is_some(),
        },
    )?;
    let mut animation = if let Some((at, sequence)) = fields.remove("Sequence") {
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
        let directional_transition = fields.contains_key("When.Replaces")
            && animation.infantry.as_ref().is_some_and(|seq| {
                seq.actions[0].is_some() && seq.actions[1..].iter().all(Option::is_none)
            });
        if directional_transition {
            animation.idle = animation.infantry.as_ref().unwrap().layout(0).unwrap();
        }
        super::super::building::validate_clips(
            fields,
            source,
            section,
            line,
            animation.moving.is_some()
                || animation.fire.is_some()
                || (animation.infantry.is_some() && !directional_transition),
        )?;
    }
    let (prone_tag, action_tags, inf_death_warheads) = bindings::actions(
        fields,
        bindings::ActionInput {
            source,
            section,
            animation: &animation,
            sequences,
            symbols,
            vxl,
            is_layer: layer_name.is_some(),
        },
    )?;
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
    let (fire_flh, fire_beam) = bindings::weapons(fields, source, section, rules, symbols, index)?;
    let fire_pivot: i32 = number(fields, source, section, "FirePivot", 0)?;
    if fire_pivot != 0 && (fire_flh.is_empty() || fire_pivot.unsigned_abs() > 16384) {
        return Err(error(
            source,
            section,
            line,
            "FirePivot needs FireFLH and a value in -16384..16384",
        ));
    }
    let beams = super::super::beam::bindings(
        fields,
        source,
        section,
        rules,
        symbols,
        index,
        layer_name.is_some(),
    )?;
    if beams.keys().any(|(ability, kind)| {
        *kind == super::super::beam::Binding::Fire && fire_beam.contains(ability)
    }) {
        return Err(error(
            source,
            section,
            line,
            "FireEffect and FireBeam cannot bind the same ability",
        ));
    }
    if layer_name.is_none() {
        result.beam_bindings[index] = beams;
    }
    let particle = effects::particles(fields, source, section, line)?;
    let smudge_art = fields.remove("Smudge.Art");
    let smudge = effects::smudge(fields, source, section, line)?;
    if let Some((at, name)) = smudge_art {
        if layer_name.is_some() || smudge.is_none() || name.is_empty() || name.contains(':') {
            return Err(error(
                source,
                section,
                at,
                "Smudge.Art requires a primary Smudge and a nonempty art name",
            ));
        }
        result.smudge_bindings[index] = Some(name.to_ascii_lowercase());
    }
    let state_tint = extended::state_tint(fields, source, section, line, symbols)?;
    let light = extended::light(fields, source, section, line)?;
    let flash = super::super::impact::flash(fields, source, section, line)?;
    let trail = super::super::impact::trail(fields, source, section)?;
    let debris = extended::debris(
        fields,
        source,
        section,
        line,
        symbols,
        &mut result.animations.fragments,
    )?;
    if layer_name.is_some()
        && (state_tint.is_some()
            || light.is_some()
            || flash.is_some()
            || trail.is_some()
            || debris.is_some())
    {
        return Err(error(
            source,
            section,
            line,
            "Tint, Light, Flash, Trail and Debris require the primary Visual",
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
    let fallback_flash = layer_name.is_none() && primary_flag(fields, "FallbackFlash", true)?;
    let (pickable, pick_through, hide_pending_blueprint) = if layer_name.is_none() {
        let hide_pending = match fields.remove("PendingBlueprint") {
            None => false,
            Some((_, value)) if value == "Show" => false,
            Some((_, value)) if value == "Hide" => true,
            Some((at, _)) => {
                return Err(error(
                    source,
                    section,
                    at,
                    "PendingBlueprint must be Show or Hide",
                ));
            }
        };
        (
            primary_flag(fields, "Pickable", true)?,
            primary_flag(fields, "PickThrough", false)?,
            hide_pending,
        )
    } else {
        (true, false, false)
    };
    let writes_depth = primary.map_or_else(
        || {
            rules.templates()[index].locomotor.is_none()
                || matches!(depth_mode, ShpDepthMode::Building(_))
        },
        |def| def.writes_depth,
    );
    let depth_parameter = |fields: &mut Fields, key: &str, default: i32, min: i32, max: i32| {
        let Some((at, value)) = fields.remove(key) else {
            return Ok(default);
        };
        let value = value
            .parse::<i32>()
            .map_err(|_| error(source, section, at, format!("invalid {key}")))?;
        if !(min..=max).contains(&value) {
            return Err(error(
                source,
                section,
                at,
                format!("{key} must be between {min} and {max}"),
            ));
        }
        Ok(value)
    };
    let slope_depth_bias = depth_parameter(
        fields,
        "SlopeDepthBias",
        primary.map_or(1, |p| p.slope_depth_bias),
        -256,
        256,
    )?;
    let cliff_depth_bias = depth_parameter(
        fields,
        "CliffDepthBias",
        primary.map_or(1, |p| p.cliff_depth_bias),
        -256,
        256,
    )?;
    let cliff_depth_height = depth_parameter(
        fields,
        "CliffDepthHeight",
        primary.map_or(4, |p| i32::from(p.cliff_depth_height)),
        1,
        i32::from(i16::MAX),
    )? as i16;
    let motion = |fields: &mut Fields, key: &str| {
        motion::offset(source, section, fields, key, layer_name.is_some())
    };
    let factory_exit = motion(fields, "FactoryExit")?;
    let door_ticks = depth_parameter(fields, "FactoryDoorTicks", 0, 1, u16::MAX.into())? as u16;
    let has_bias = fields.contains_key("FactoryExitDepthBias");
    let exit_depth_bias = depth_parameter(fields, "FactoryExitDepthBias", 0, -128, 128)? as i16;
    if (has_bias || door_ticks != 0) && factory_exit.is_none() {
        return Err(error(
            source,
            section,
            line,
            "FactoryDoorTicks and FactoryExitDepthBias require FactoryExit",
        ));
    }
    let dock_motion = motion(fields, "DockMotion")?;
    if dock_motion.is_some_and(|[_, _, ticks]| {
        rules.templates()[index]
            .route_cycle
            .as_ref()
            .is_none_or(|cycle| cycle.unload_ticks <= ticks as u64)
    }) {
        return Err(error(
            source,
            section,
            line,
            "DockMotion requires a longer RouteCycle.UnloadTicks",
        ));
    }
    let visual = VisualDef {
        factory_exit: factory_exit.map(|[x, y, ticks]| crate::visuals::config::FactoryExit {
            offset: [x, y],
            ticks: ticks as u8,
            door_ticks,
            depth_bias: exit_depth_bias,
        }),
        dock_motion,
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
        writes_depth,
        slope_depth_bias,
        cliff_depth_bias,
        cliff_depth_height,
        body_half,
        depth_bias,
        shadow,
        no_shadow,
        shadow_index,
        shadow_offset,
        shadow_image,
        shadow_frame,
        idle: animation.idle,
        infantry: animation.infantry,
        prone_tag,
        action_tags,
        body_turn_per_tick,
        vehicle_motion,
        impact_shake,
        cloak_fade,
        state_tint,
        light,
        flash,
        trail,
        debris,
        moving: animation.moving,
        fire: animation.fire,
        inf_death: animation.inf_death,
        inf_death_warheads,
        remap,
        alpha,
        fallback_flash,
        fire_pivot,
        fire_flh,
        fire_beam,
        particle,
        smudge,
        hide_pending_blueprint,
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
        if state.unloading.is_some() && primary.is_none_or(|p| p.factory_exit.is_none()) {
            return Err(error(
                source,
                section,
                line,
                "When.Unloading requires FactoryExit on the primary visual",
            ));
        }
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
