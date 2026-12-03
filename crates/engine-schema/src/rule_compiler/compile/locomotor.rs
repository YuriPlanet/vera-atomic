// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Typed compilation of locomotor and projectile flight definitions.

use super::super::error;
use super::super::parse::{Fixed, Reader};
use super::super::typed::{LocomotorDef, LocomotorMode, ProjectileFlightDef, Trajectory};

pub(super) fn compile(reader: &mut Reader<'_>) -> LocomotorDef {
    let section = reader.section;
    let mode = reader.optional("Mode");
    let speed = reader.optional::<Fixed>("Speed").map(|v| v.0);
    let trajectory = reader.optional::<Trajectory>("Trajectory");
    let height = reader.optional::<Fixed>("Height").map(|v| v.0);
    let flight_time = reader.optional::<i64>("FlightTime");
    let scatter = reader.optional::<Fixed>("Scatter").map(|v| v.0);
    let turn_rate = reader.optional::<Fixed>("TurnRate").map(|v| v.0);
    let lifetime = reader.optional::<i64>("Lifetime");
    if let Some(field) = section.fields.get("Speed")
        && let Some(value) = speed
        && !(1..=(1i64 << 32)).contains(&value)
    {
        reader.report(field, "Speed must be greater than 0 and at most 1");
    }
    let trajectory_value = trajectory.unwrap_or(Trajectory::Linear);
    let mut invalid = Vec::new();
    let flight_fields = [
        "Trajectory",
        "Height",
        "FlightTime",
        "Scatter",
        "TurnRate",
        "Lifetime",
    ];
    if mode != Some(LocomotorMode::Ballistic)
        && flight_fields
            .iter()
            .any(|key| section.fields.contains_key(*key))
    {
        invalid.push("projectile flight fields require Mode=Ballistic");
    }
    if height.is_some_and(|v| !(0..=(1024_i64 << 32)).contains(&v)) {
        invalid.push("Height must be between 0 and 1024 cells");
    }
    if scatter.is_some_and(|v| !(0..=(64_i64 << 32)).contains(&v)) {
        invalid.push("Scatter must be between 0 and 64 cells");
    }
    if turn_rate.is_some_and(|v| !(1..=(1_i64 << 32)).contains(&v)) {
        invalid.push("TurnRate must be greater than 0 and at most 1");
    }
    if flight_time.is_some_and(|v| !(1..=65535).contains(&v)) {
        invalid.push("FlightTime must be between 1 and 65535 frames");
    }
    if lifetime.is_some_and(|v| !(1..=65535).contains(&v)) {
        invalid.push("Lifetime must be between 1 and 65535 frames");
    }
    if trajectory_value == Trajectory::Arc && flight_time.unwrap_or(0) > lifetime.unwrap_or(3600) {
        invalid.push("FlightTime cannot exceed Lifetime");
    }
    match trajectory_value {
        Trajectory::Arc => {
            if height.is_none_or(|v| v <= 0) || flight_time.is_none() {
                invalid.push("Arc requires positive Height and FlightTime");
            }
            if speed.is_some() || turn_rate.is_some() {
                invalid.push("Arc uses FlightTime, not Speed or TurnRate");
            }
        }
        Trajectory::Guided => {
            if turn_rate.is_none() {
                invalid.push("Guided requires TurnRate");
            }
            if height.is_some() || flight_time.is_some() {
                invalid.push("Guided does not use Height or FlightTime");
            }
        }
        Trajectory::Vertical | Trajectory::Raise => {
            if height.is_none_or(|v| v <= 0) {
                invalid.push("Vertical and Raise require positive Height");
            }
            if flight_time.is_some() || turn_rate.is_some() {
                invalid.push("Vertical and Raise do not use FlightTime or TurnRate");
            }
        }
        Trajectory::Linear => {
            if height.is_some() || flight_time.is_some() || turn_rate.is_some() {
                invalid.push("Linear does not use Height, FlightTime or TurnRate");
            }
        }
    }
    for message in invalid {
        reader.errors.push(error(
            &section.location.source,
            &section.location.section,
            section.location.line,
            message,
        ));
    }
    LocomotorDef {
        mode,
        speed: speed.or_else(|| {
            matches!(
                mode,
                Some(
                    LocomotorMode::GroundTrack
                        | LocomotorMode::GroundWheel
                        | LocomotorMode::Infantry
                )
            )
            .then_some(1i64 << 32)
        }),
        projectile: (mode == Some(LocomotorMode::Ballistic)).then_some(ProjectileFlightDef {
            trajectory: trajectory_value,
            height: height.unwrap_or(0),
            flight_time: flight_time.unwrap_or(0).clamp(0, 65535) as u32,
            scatter: scatter.unwrap_or(0),
            turn_rate: turn_rate.unwrap_or(0),
            lifetime: lifetime.unwrap_or(3600).clamp(1, 65535) as u32,
        }),
    }
}
