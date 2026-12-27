// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Template-local illumination hints, independent of gameplay and artwork.
use crate::ini::{Fields, IniError, diagnostic, number};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Illumination {
    pub extra_light: i32,
    /// Local projection receiver plane above the visible footprint, in leptons.
    pub receiver_height: u16,
    /// Scale of the altitude contribution only. Ambient and ground lighting stay unchanged.
    pub air_level_scale: f32,
    /// Preserve palette hues while retaining the cell brightness.
    pub intensity_only: bool,
    /// Visibility is in leptons, 256 per cell. Zero disables the source.
    pub visibility: f32,
    pub intensity: f32,
    pub tint: [f32; 3],
}

#[cfg(feature = "window")]
impl Illumination {
    pub(crate) fn modifies_sample(&self) -> bool {
        self.extra_light != 0 || self.air_level_scale > 0.0 || self.intensity_only
    }
}

pub(super) fn compile(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
) -> Result<Illumination, IniError> {
    let extra_light: i32 = number(fields, source, section, "ExtraLight", 0)?;
    if !(-2000..=2000).contains(&extra_light) {
        return Err(diagnostic(
            source,
            section,
            line,
            "ExtraLight must be -2000..=2000",
        ));
    }
    let visibility: f32 = number(fields, source, section, "LightVisibility", 0.0)?;
    let intensity: f32 = number(fields, source, section, "LightIntensity", 0.0)?;
    let tint = [
        number(fields, source, section, "LightRedTint", 0.0)?,
        number(fields, source, section, "LightGreenTint", 0.0)?,
        number(fields, source, section, "LightBlueTint", 0.0)?,
    ];
    if !visibility.is_finite()
        || !(0.0..=8192.0).contains(&visibility)
        || !intensity.is_finite()
        || !(-2.0..=2.0).contains(&intensity)
        || tint
            .iter()
            .any(|v: &f32| !v.is_finite() || !(-2.0..=2.0).contains(v))
    {
        return Err(diagnostic(
            source,
            section,
            line,
            "invalid illumination values",
        ));
    }
    Ok(Illumination {
        extra_light,
        receiver_height: super::effects::bounded(
            fields,
            source,
            section,
            "ReceiverHeight",
            0u16,
            0..=8192,
        )?,
        air_level_scale: super::effects::bounded(
            fields,
            source,
            section,
            "AirLevelScale",
            0.0,
            0.0..=2.0,
        )?,
        intensity_only: super::effects::flag(fields, source, section, "IntensityOnly")?,
        visibility,
        intensity,
        tint,
    })
}
