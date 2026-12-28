// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional client-only vehicle motion presentation.
use crate::ini::{Fields, IniError, diagnostic as error, number};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VehicleMotionConfig {
    pub float: Option<FloatMotion>,
    pub ground_sample_radius: i64,
    pub rock_scale: f32,
    pub fire_kick: u16,
    pub contact_kick: u16,
    pub rock_damping: f32,
    pub weight: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FloatMotion {
    pub height: u16,
    pub amplitude: u16,
    pub period: u16,
    pub condition: Option<engine_schema::ConditionId>,
}

pub(super) fn compile(
    symbols: &engine_schema::Symbols,
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    primary_vxl: bool,
) -> Result<Option<VehicleMotionConfig>, IniError> {
    const KEYS: [&str; 10] = [
        "FloatHeight",
        "FloatAmplitude",
        "FloatPeriod",
        "FloatCondition",
        "GroundSampleRadius",
        "HullRockScale",
        "HullRecoil",
        "HullContactKick",
        "HullRockDamping",
        "HullWeight",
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
    let float = if KEYS[..4].iter().any(|key| fields.contains_key(*key)) {
        let height =
            super::effects::bounded(fields, source, section, "FloatHeight", 0u16, 1..=1024)?;
        let amplitude = super::effects::bounded(
            fields,
            source,
            section,
            "FloatAmplitude",
            0u16,
            0..=if height == 0 { 1024 } else { height },
        )?;
        let period = number(fields, source, section, "FloatPeriod", 0u16)?;
        if (height == 0 && amplitude == 0) || (period > 0) != (amplitude > 0) || period == 1 {
            return Err(error(
                source,
                section,
                line,
                "use FloatHeight or FloatAmplitude with FloatPeriod >= 2",
            ));
        }
        let condition = fields
            .remove("FloatCondition")
            .map(|(at, name)| {
                symbols
                    .iter()
                    .find(|s| s.kind == engine_schema::RuleKind::Condition && s.name == name)
                    .map(|s| engine_schema::ConditionId(s.id))
                    .ok_or_else(|| error(source, section, at, "unknown FloatCondition"))
            })
            .transpose()?;
        Some(FloatMotion {
            height,
            amplitude,
            period,
            condition,
        })
    } else {
        None
    };
    let weight = if fields.contains_key("HullWeight") {
        Some(super::effects::bounded(
            fields,
            source,
            section,
            "HullWeight",
            1.0,
            0.001..=10000.0,
        )?)
    } else {
        None
    };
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
    let fire_kick = super::effects::bounded(fields, source, section, "HullRecoil", 0, 0..=2048)?;
    let contact_kick =
        super::effects::bounded(fields, source, section, "HullContactKick", 0, 0..=2048)?;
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
    Ok((float.is_some()
        || ground_sample_radius > 0
        || rock_scale != 0.0
        || fire_kick != 0
        || contact_kick != 0
        || weight.is_some())
    .then_some(VehicleMotionConfig {
        float,
        weight,
        ground_sample_radius,
        rock_scale,
        fire_kick,
        contact_kick,
        rock_damping,
    }))
}
