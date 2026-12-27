// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Fields, IniError, Rules, array, effects, error, number};
use crate::visuals::voxel::HeightScale;

pub(super) struct Shadow {
    pub shadow: bool,
    pub no_shadow: bool,
    pub shadow_index: u32,
    pub shadow_scale: Option<HeightScale>,
    pub shadow_offset: [i32; 2],
    pub shadow_image: Option<String>,
    pub shadow_frame: u32,
}

pub(super) fn compile(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    vxl: bool,
    disabled: bool,
    (rules, index): (&Rules, usize),
) -> Result<Shadow, IniError> {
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
    let shadow = effects::flag(fields, source, section, "Shadow")?;
    let no_shadow = effects::flag(fields, source, section, "NoShadow")? || disabled;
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
    let shadow_scale = if let Some((at, value)) = fields.remove("ShadowByHeight") {
        let parse = || {
            let mut values = value.split(',').map(str::trim);
            let base: f32 = values.next()?.parse().ok()?;
            let minimum: f32 = values.next()?.parse().ok()?;
            let reference = match values.next() {
                Some(height) => f32::from(height.parse::<u16>().ok()?),
                None => {
                    let motion = rules.templates().get(index)?.locomotor?;
                    let vector = rules
                        .locomotors
                        .get(motion.0 as usize)?
                        .vector_motion
                        .as_ref()?;
                    vector.preferred_height as f32 / (1u32 << 24) as f32
                }
            };
            (values.next().is_none()
                && vxl
                && (shadow || no_shadow)
                && reference > 0.
                && (0.001..=1.).contains(&base)
                && (0.001..=base).contains(&minimum))
            .then_some(HeightScale {
                base,
                minimum,
                reference,
            })
        };
        Some(parse().ok_or_else(|| error(
            source, section, at,
            "ShadowByHeight needs a projected VXL shadow, base,minimum in 0.001..=1 and optional positive reference height in leptons (defaults to PreferredHeight)"
        ))?)
    } else {
        None
    };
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
    Ok(Shadow {
        shadow,
        no_shadow,
        shadow_index,
        shadow_scale,
        shadow_offset,
        shadow_image,
        shadow_frame,
    })
}
