// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional client-only vehicle motion presentation.
use crate::ini::{Fields, IniError, diagnostic as error, number};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VehicleMotionConfig {
    pub ground_sample_radius: i64,
    pub rock_scale: f32,
    pub rock_damping: f32,
}

pub(super) fn compile(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    primary_vxl: bool,
) -> Result<Option<VehicleMotionConfig>, IniError> {
    const KEYS: [&str; 3] = ["GroundSampleRadius", "HullRockScale", "HullRockDamping"];
    let present = KEYS.iter().any(|key| fields.contains_key(*key));
    if present && !primary_vxl {
        return Err(error(
            source,
            section,
            line,
            "vehicle motion requires a primary VXL Visual",
        ));
    }
    let radius: f64 = number(fields, source, section, "GroundSampleRadius", 0.0)?;
    if !(0.0..=0.5).contains(&radius) {
        return Err(error(
            source,
            section,
            line,
            "GroundSampleRadius must be 0..=0.5 cells",
        ));
    }
    let ground_sample_radius = (radius * (1_i64 << 32) as f64).round() as i64;
    let rock_scale: f32 = number(fields, source, section, "HullRockScale", 0.0)?;
    let rock_damping: f32 = number(fields, source, section, "HullRockDamping", 0.0)?;
    if !rock_scale.is_finite()
        || !(0.0..=1.0).contains(&rock_scale)
        || !rock_damping.is_finite()
        || !(0.0..=1.0).contains(&rock_damping)
    {
        return Err(error(
            source,
            section,
            line,
            "vehicle motion scale and damping must be 0..=1",
        ));
    }
    Ok(
        (ground_sample_radius > 0 || rock_scale != 0.0).then_some(VehicleMotionConfig {
            ground_sample_radius,
            rock_scale,
            rock_damping,
        }),
    )
}
