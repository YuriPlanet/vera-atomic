// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compile presentation-only INI against an existing rule symbol table.
use super::VisualError;
use engine_assets::pal_file::Color;
use engine_render_proto::Entity;
use engine_render_proto::fx::{CueKind, Point};
use engine_schema::{RuleKind, Rules, Symbols, ini_text};
use std::collections::{BTreeMap, BTreeSet};

const MAX_CONFIG_BYTES: usize = 1024 * 1024;
const Q32: f64 = 4_294_967_296.0;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VisualKind {
    Shp,
    Vxl { hva: String },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Remap {
    None,
    House,
}

/// Per-pixel SHP depth approximation in screen-pixel units.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum ShpDepthMode {
    Vertical,
    Flat,
    /// Follow the projected ground plane: lower image rows are nearer.
    Ground,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameLayout {
    pub start: u32,
    pub facings: u16,
    pub facing_stride: u32,
    pub frames: u32,
    pub ticks_per_frame: u32,
    /// Rotation of source-facing 0 in u16-turn units.
    pub facing_offset: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VisualPose {
    Idle { elapsed_frames: u64 },
    Firing { elapsed_frames: u64 },
}

impl FrameLayout {
    pub(crate) fn max_frame(self, vxl: bool) -> Option<u32> {
        let facing = if vxl {
            0
        } else {
            u32::from(self.facings.checked_sub(1)?).checked_mul(self.facing_stride)?
        };
        self.start
            .checked_add(facing)?
            .checked_add(self.frames.checked_sub(1)?)
    }

    pub fn frame(self, facing: u16, elapsed: u64) -> Option<u32> {
        if self.facings == 0 || self.frames == 0 || self.ticks_per_frame == 0 {
            return None;
        }
        let direction =
            u32::from(facing.wrapping_add(self.facing_offset)) * u32::from(self.facings) / 65_536;
        let step = (elapsed / u64::from(self.ticks_per_frame)) % u64::from(self.frames);
        self.start
            .checked_add(direction.checked_mul(self.facing_stride)?)?
            .checked_add(step as u32)
    }
}

impl VisualDef {
    /// Pick this part's firing window independently, falling back to global idle time.
    pub fn pose(&self, now: u64, firing_started: Option<u64>) -> VisualPose {
        if let Some(elapsed) = firing_started.and_then(|started| now.checked_sub(started))
            && let Some(fire) = self.fire
            && elapsed < u64::from(fire.frames) * u64::from(fire.ticks_per_frame)
        {
            VisualPose::Firing {
                elapsed_frames: elapsed,
            }
        } else {
            VisualPose::Idle {
                elapsed_frames: now,
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct VisualDef {
    pub template_id: u32,
    pub template_name: String,
    pub kind: VisualKind,
    pub image: String,
    pub palette: String,
    /// Optional voxel lighting table, independent of the gameplay rules.
    pub vpl: Option<String>,
    /// Pixels subtracted from the SHP canvas or VXL raster's foot-relative origin.
    pub anchor: [i32; 2],
    pub(crate) depth_mode: ShpDepthMode,
    pub(crate) depth_bias: i32,
    pub idle: FrameLayout,
    pub fire: Option<FrameLayout>,
    pub remap: Remap,
    pub alpha: Option<f32>,
    /// F/L/H in leptons, indexed by logical weapon-slot ID.
    pub fire_flh: BTreeMap<u32, [i32; 3]>,
    pub fire_beam: BTreeSet<u32>,
}

/// An independently cached image attached to the same logical entity.
#[derive(Clone, Debug)]
pub struct VisualLayer {
    pub(crate) visual: VisualDef,
    pub behind: bool,
    pub turret_facing: bool,
    pub show_blueprint: bool,
    pub pickable: bool,
}
impl VisualLayer {
    pub fn pose(&self, now: u64, firing_started: Option<u64>) -> VisualPose {
        self.visual.pose(now, firing_started)
    }
}

#[derive(Clone, Debug)]
pub struct VisualConfig {
    pub(crate) defs: Vec<Option<VisualDef>>,
    pub(crate) layers: Vec<Vec<VisualLayer>>,
    pub(crate) rules_alpha: Vec<Option<f32>>,
    pub(crate) houses: [Option<[Color; 16]>; 32],
}

type Fields = BTreeMap<String, (usize, String)>;
fn error(source: &str, section: &str, line: usize, message: impl Into<String>) -> VisualError {
    VisualError {
        source: source.into(),
        section: section.into(),
        line,
        message: message.into(),
    }
}
fn take(fields: &mut Fields, key: &str) -> Option<(usize, String)> {
    fields.remove(key)
}
fn required(
    fields: &mut Fields,
    source: &str,
    section: &str,
    key: &str,
    line: usize,
) -> Result<String, VisualError> {
    let (at, value) =
        take(fields, key).ok_or_else(|| error(source, section, line, format!("missing {key}")))?;
    if value.is_empty() {
        return Err(error(source, section, at, format!("empty {key}")));
    }
    Ok(value)
}
fn number<T: std::str::FromStr>(
    fields: &mut Fields,
    source: &str,
    section: &str,
    key: &str,
    default: T,
) -> Result<T, VisualError> {
    match take(fields, key) {
        None => Ok(default),
        Some((line, value)) => value
            .parse()
            .map_err(|_| error(source, section, line, format!("invalid {key}"))),
    }
}
fn array<const N: usize>(
    source: &str,
    section: &str,
    line: usize,
    key: &str,
    text: &str,
) -> Result<[i32; N], VisualError> {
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
fn parse_alpha(source: &str, section: &str, line: usize, value: &str) -> Result<f32, VisualError> {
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
) -> Result<FrameLayout, VisualError> {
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
    ) -> Result<Self, VisualError> {
        if text.len() > MAX_CONFIG_BYTES {
            return Err(error(source, "", 0, "visual INI exceeds size limit"));
        }
        let mut sections: BTreeMap<String, (usize, Fields)> = BTreeMap::new();
        let mut current = None;
        for line in ini_text::lines(text) {
            if line.content.is_empty() {
                continue;
            }
            if line.content.starts_with('[') {
                let section = line
                    .section()
                    .ok_or_else(|| error(source, "", line.number, "invalid section"))?
                    .trim()
                    .to_owned();
                if sections
                    .insert(section.clone(), (line.number, Fields::new()))
                    .is_some()
                {
                    return Err(error(source, &section, line.number, "duplicate section"));
                }
                current = Some(section);
            } else {
                let section = current
                    .as_ref()
                    .ok_or_else(|| error(source, "", line.number, "field outside section"))?;
                let (key, value) = line
                    .pair()
                    .ok_or_else(|| error(source, section, line.number, "expected key=value"))?;
                let key = key.trim().to_owned();
                if key.is_empty()
                    || sections
                        .get_mut(section)
                        .unwrap()
                        .1
                        .insert(key.clone(), (line.number, value.trim().into()))
                        .is_some()
                {
                    return Err(error(
                        source,
                        section,
                        line.number,
                        format!("empty or duplicate field {key}"),
                    ));
                }
            }
        }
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
        for (section, (line, mut fields)) in sections {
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
                let colors = required(&mut fields, source, &section, "Colors", line)?;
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
                let kind = required(&mut fields, source, &section, "Kind", line)?;
                let image = required(&mut fields, source, &section, "Image", line)?;
                let palette = required(&mut fields, source, &section, "Palette", line)?;
                let kind = match kind.as_str() {
                    "SHP" => VisualKind::Shp,
                    "VXL" => VisualKind::Vxl {
                        hva: required(&mut fields, source, &section, "HVA", line)?,
                    },
                    _ => return Err(error(source, &section, line, "Kind must be SHP or VXL")),
                };
                let vpl = take(&mut fields, "VPL")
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
                let anchor = take(&mut fields, "Anchor")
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
                let depth_field = take(&mut fields, "DepthMode");
                let bias_field = take(&mut fields, "DepthBias");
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
                let remap = match take(&mut fields, "Remap")
                    .as_ref()
                    .map(|(_, value)| value.as_str())
                    .unwrap_or("None")
                {
                    "None" => Remap::None,
                    "House" => Remap::House,
                    _ => return Err(error(source, &section, line, "Remap must be None or House")),
                };
                let alpha = take(&mut fields, "Alpha")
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
                    let behind = match take(&mut fields, "Order")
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
                    let turret_facing = match take(&mut fields, "Facing")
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
                    let show_blueprint = match take(&mut fields, "Blueprint")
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
                    let pickable = match take(&mut fields, "Pickable")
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

    pub fn definition(&self, template: u32) -> Option<&VisualDef> {
        self.defs.get(template as usize)?.as_ref()
    }
    pub fn layers(&self, template: u32) -> &[VisualLayer] {
        self.layers
            .get(template as usize)
            .map_or(&[], Vec::as_slice)
    }
    pub fn fire_duration(&self, template: u32) -> Option<u64> {
        self.definition(template)
            .and_then(|def| def.fire)
            .into_iter()
            .chain(
                self.layers(template)
                    .iter()
                    .filter_map(|layer| layer.visual.fire),
            )
            .map(|layout| u64::from(layout.frames) * u64::from(layout.ticks_per_frame))
            .max()
    }
    pub fn alpha(&self, entity: &Entity) -> f32 {
        self.definition(entity.template_id)
            .and_then(|def| def.alpha)
            .or_else(|| {
                self.rules_alpha
                    .get(entity.template_id as usize)
                    .copied()
                    .flatten()
            })
            .unwrap_or(if entity.blueprint_pending { 0.5 } else { 1.0 })
    }
    pub fn house_colors(&self, house: u32) -> Option<&[Color; 16]> {
        self.houses.get(house as usize)?.as_ref()
    }

    pub fn is_beam(&self, cue: &CueKind) -> bool {
        let CueKind::WeaponFired {
            source_template,
            weapon_slot,
            ..
        } = *cue
        else {
            return false;
        };
        self.definition(source_template)
            .is_some_and(|def| def.fire_beam.contains(&weapon_slot))
    }

    /// Resolve a configured visual-only FLH from the committed shot pose.
    /// Leptons use 256 per world cell. Positive L is left of the facing.
    pub fn muzzle(&self, cue: &CueKind) -> Option<Point> {
        let CueKind::WeaponFired {
            source_template,
            weapon_slot,
            source_pose,
            facing,
            ..
        } = *cue
        else {
            return None;
        };
        let &[forward, left, height] = self
            .definition(source_template)?
            .fire_flh
            .get(&weapon_slot)?;
        let angle = f64::from(facing) * std::f64::consts::TAU / 65_536.0;
        let (sin, cos) = angle.sin_cos();
        let scale = (1_u64 << 24) as f64;
        let dx = ((f64::from(forward) * cos + f64::from(left) * sin) * scale).round() as i64;
        let dy = ((f64::from(forward) * sin - f64::from(left) * cos) * scale).round() as i64;
        let dz = i64::from(height) * (1_i64 << 24);
        Some(Point {
            x: source_pose.position.x.saturating_add(dx),
            y: source_pose.position.y.saturating_add(dy),
            z: source_pose.position.z.saturating_add(dz),
        })
    }
}
