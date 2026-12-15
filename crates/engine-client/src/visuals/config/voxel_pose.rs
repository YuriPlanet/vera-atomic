// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Explicit Atomic presentation settings for a voxel part or projectile.
use crate::ini::{Fields, IniError, diagnostic as error, number};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VoxelPoseConfig {
    pub velocity: bool,
    /// Horizontal threshold in Q32.32 cells per frame, then pitch and roll in degrees.
    pub flight_tilt: Option<(i64, i16, i16)>,
    pub slerp: bool,
    pub firers_palette: bool,
    pub turret_offset: [i16; 3],
    pub barrel_pivot: [i16; 3],
    pub scale_pivot: [i16; 3],
    pub pitch: i16,
    pub scale_percent: u16,
}

impl Default for VoxelPoseConfig {
    fn default() -> Self {
        Self {
            velocity: false,
            flight_tilt: None,
            slerp: false,
            firers_palette: false,
            turret_offset: [0; 3],
            barrel_pivot: [0; 3],
            scale_pivot: [0; 3],
            pitch: 0,
            scale_percent: 100,
        }
    }
}

impl VoxelPoseConfig {
    pub(crate) fn tracks_orientation(self) -> bool {
        self.velocity || self.flight_tilt.is_some()
    }
}

fn vector(
    fields: &mut Fields,
    source: &str,
    section: &str,
    key: &str,
) -> Result<[i16; 3], IniError> {
    let Some((line, value)) = fields.remove(key) else {
        return Ok([0; 3]);
    };
    let values = value
        .split(',')
        .map(|part| part.trim().parse::<i16>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| error(source, section, line, format!("invalid {key}")))?;
    let values: [i16; 3] = values.try_into().map_err(|_| {
        error(
            source,
            section,
            line,
            format!("{key} requires three values"),
        )
    })?;
    if values.iter().any(|value| value.unsigned_abs() > 512) {
        return Err(error(
            source,
            section,
            line,
            format!("{key} outside supported range"),
        ));
    }
    Ok(values)
}

fn flag(fields: &mut Fields, source: &str, section: &str, key: &str) -> Result<bool, IniError> {
    let Some((line, value)) = fields.remove(key) else {
        return Ok(false);
    };
    match value.as_str() {
        "yes" => Ok(true),
        "no" => Ok(false),
        _ => Err(error(
            source,
            section,
            line,
            format!("{key} must be yes or no"),
        )),
    }
}

pub(super) fn compile(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    vxl: bool,
    layer: bool,
) -> Result<Option<VoxelPoseConfig>, IniError> {
    const KEYS: [&str; 11] = [
        "FlightTiltSpeed",
        "FlightPitch",
        "FlightRoll",
        "VoxelVelocity",
        "VoxelSlerp",
        "FirersPalette",
        "TurretOffset3D",
        "BarrelPivot",
        "ScalePivot",
        "BarrelPitch",
        "VoxelScale",
    ];
    if !KEYS.iter().any(|key| fields.contains_key(*key)) {
        return Ok(None);
    }
    if !vxl {
        return Err(error(source, section, line, "voxel pose requires VXL"));
    }
    let flight_tilt = if ["FlightTiltSpeed", "FlightPitch", "FlightRoll"]
        .iter()
        .any(|key| fields.contains_key(*key))
    {
        let speed: f64 = number(fields, source, section, "FlightTiltSpeed", 0.0)?;
        let pitch: i16 = number(fields, source, section, "FlightPitch", 0)?;
        let roll: i16 = number(fields, source, section, "FlightRoll", 0)?;
        if !(0.0..=65535.0).contains(&speed)
            || !(-90..=90).contains(&pitch)
            || !(0..=90).contains(&roll)
            || (pitch == 0 && roll == 0)
        {
            return Err(error(
                source,
                section,
                line,
                "invalid flight tilt speed or angles",
            ));
        }
        Some((
            (speed * ((1_i64 << 32) as f64 / 64.0)).round() as i64,
            pitch,
            roll,
        ))
    } else {
        None
    };
    let value = VoxelPoseConfig {
        flight_tilt,
        velocity: flag(fields, source, section, "VoxelVelocity")?,
        slerp: flag(fields, source, section, "VoxelSlerp")?,
        firers_palette: flag(fields, source, section, "FirersPalette")?,
        turret_offset: vector(fields, source, section, "TurretOffset3D")?,
        barrel_pivot: vector(fields, source, section, "BarrelPivot")?,
        scale_pivot: vector(fields, source, section, "ScalePivot")?,
        pitch: number(fields, source, section, "BarrelPitch", 0)?,
        scale_percent: number(fields, source, section, "VoxelScale", 100)?,
    };
    if value.pitch.unsigned_abs() > 16384 || !(1..=400).contains(&value.scale_percent) {
        return Err(error(
            source,
            section,
            line,
            "voxel pitch or scale outside supported range",
        ));
    }
    if value.velocity && value.flight_tilt.is_some() {
        return Err(error(
            source,
            section,
            line,
            "flight tilt conflicts with VoxelVelocity",
        ));
    }
    if layer && (value.tracks_orientation() || value.firers_palette) {
        return Err(error(
            source,
            section,
            line,
            "motion tracking and FirersPalette require a primary Visual",
        ));
    }
    Ok(Some(value))
}
