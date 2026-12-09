// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional client-only vehicle motion presentation.
use crate::ini::{Fields, IniError, diagnostic as error, number};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VehicleMotionConfig {
    pub rock_scale: f32,
    pub rock_damping: f32,
    pub return_delay: u16,
    pub return_rate: u16,
}

pub(super) fn compile(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    primary_vxl: bool,
) -> Result<Option<VehicleMotionConfig>, IniError> {
    const KEYS: [&str; 4] = [
        "HullRockScale",
        "HullRockDamping",
        "TurretReturnDelayFrames",
        "TurretReturnRate",
    ];
    let present = KEYS.iter().any(|key| fields.contains_key(*key));
    if present && !primary_vxl {
        return Err(error(
            source,
            section,
            line,
            "vehicle motion requires a primary VXL Visual",
        ));
    }
    let rock_scale: f32 = number(fields, source, section, "HullRockScale", 0.0)?;
    let rock_damping: f32 = number(fields, source, section, "HullRockDamping", 0.0)?;
    let return_delay: u16 = number(fields, source, section, "TurretReturnDelayFrames", 0)?;
    let return_rate: u16 = number(fields, source, section, "TurretReturnRate", 0)?;
    if !rock_scale.is_finite()
        || !(0.0..=1.0).contains(&rock_scale)
        || !rock_damping.is_finite()
        || !(0.0..=1.0).contains(&rock_damping)
        || return_rate > 32768
    {
        return Err(error(
            source,
            section,
            line,
            "vehicle motion scale and damping must be 0..=1 and return rate 0..=32768",
        ));
    }
    Ok(
        (rock_scale != 0.0 || return_rate != 0).then_some(VehicleMotionConfig {
            rock_scale,
            rock_damping,
            return_delay,
            return_rate,
        }),
    )
}
