// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Fields, IniError, array, effects, error, number};

pub(super) struct Shadow {
    pub shadow: bool,
    pub no_shadow: bool,
    pub shadow_index: u32,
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
        shadow_offset,
        shadow_image,
        shadow_frame,
    })
}
