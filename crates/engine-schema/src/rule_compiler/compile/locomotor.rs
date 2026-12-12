// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compile locomotor and legacy projectile syntax into orthogonal controller data.

use super::super::error;
use super::super::parse::{Fixed, Index, Parse, Reader, call};
use super::super::terrain::{LandSpeeds, SurfaceMask};
use super::super::typed::{
    CornerArc, GroundContactPolicy, InitialAim, LOCOMOTOR_SPEED_SCALE, LocomotorDef, LocomotorMode,
    MAX_AUTHORED_SPEED, MAX_COLLISION_TAGS, SubCellSlots, VectorMotionDef, slope_speed_resolves,
};
use crate::TagId;

const MAX_GROUND_TURN_RAW: i64 = 128_i64 << 32;
const GROUND_TURN_SCALE: i128 = 256;

#[derive(Clone, Copy, Eq, PartialEq)]
enum LegacyTrajectory {
    Linear,
    Arc,
    Guided,
    Vertical,
    Raise,
}
impl Parse for LegacyTrajectory {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        match s.trim() {
            "Linear" => Ok(Self::Linear),
            "Arc" => Ok(Self::Arc),
            "Guided" => Ok(Self::Guided),
            "Vertical" => Ok(Self::Vertical),
            "Raise" => Ok(Self::Raise),
            _ => Err(format!("unknown trajectory {s}")),
        }
    }
}
impl Parse for InitialAim {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        match s.trim() {
            "None" => Ok(Self::None),
            "Full" => Ok(Self::Full),
            "Horizontal" => Ok(Self::Horizontal),
            _ => bool::parse(s, index).map(|value| if value { Self::Full } else { Self::None }),
        }
    }
}
struct Vector3((i64, i64, i64));
impl Parse for Vector3 {
    fn calculated(n: super::super::preset::calc::Number) -> Result<Self, String> {
        if let super::super::preset::calc::Number::Vector([x, y, z]) = n {
            Ok(Self((x, y, z)))
        } else {
            Err("expected calculated Vector3".into())
        }
    }
    fn parse(s: &str, i: &mut Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        let [x, y, z] = args.as_slice() else {
            return Err("expected Vector3(x,y,z)".into());
        };
        if name != "Vector3" {
            return Err("expected Vector3(x,y,z)".into());
        }
        Ok(Self((
            Fixed::parse(x, i)?.0,
            Fixed::parse(y, i)?.0,
            Fixed::parse(z, i)?.0,
        )))
    }
}

pub(super) fn compile(reader: &mut Reader<'_>) -> LocomotorDef {
    let section = reader.section;
    let mode = reader.optional("Mode");
    let speed_raw = reader.optional::<Fixed>("Speed").map(|v| v.0);
    let speed_scale = LOCOMOTOR_SPEED_SCALE;
    let speed = speed_raw.map(|value| value / speed_scale);
    let legacy = reader.optional::<LegacyTrajectory>("Trajectory");
    let height = reader.optional::<Fixed>("Height").map(|v| v.0);
    let flight_time = reader.optional::<u32>("FlightTime").unwrap_or(0);
    let scatter = reader.optional::<Fixed>("Scatter").map_or(0, |v| v.0);
    let lifetime = reader
        .optional::<u32>("Lifetime")
        .or_else(|| (mode == Some(LocomotorMode::Ballistic)).then_some(3600));
    let ground_contact = reader.optional::<GroundContactPolicy>("GroundContact");
    let (ground_turn_raw, vector_turn) =
        if mode == Some(LocomotorMode::Ballistic) || mode == Some(LocomotorMode::Flight) {
            (
                MAX_GROUND_TURN_RAW,
                reader.optional::<Fixed>("TurnRate").map_or(0, |v| v.0),
            )
        } else {
            (
                reader
                    .optional::<Fixed>("TurnRate")
                    .map_or(MAX_GROUND_TURN_RAW, |v| v.0),
                0,
            )
        };
    let ground_turn = ((i128::from(ground_turn_raw.clamp(0, MAX_GROUND_TURN_RAW))
        * GROUND_TURN_SCALE)
        >> 32) as u16;
    let angle = reader
        .optional::<Fixed>("MoveWhileTurningAngle")
        .map_or(0, |v| v.0);
    let corner_speed_factor = reader
        .optional::<Fixed>("CornerSpeedFactor")
        .map_or(1_i64 << 32, |v| v.0);
    let carry_over_residual = reader.optional::<bool>("CarryOverResidual").unwrap_or(true);
    let surfaces = reader.optional("Surfaces").unwrap_or({
        if matches!(mode, Some(LocomotorMode::Flight | LocomotorMode::Ballistic)) {
            SurfaceMask::AIR
        } else {
            SurfaceMask::GROUND
        }
    });
    let nav_clearance = reader.optional::<u16>("NavClearance").unwrap_or(1);
    if !(1..=255).contains(&nav_clearance)
        && let Some(field) = section.fields.get("NavClearance")
    {
        reader.report(field, "NavClearance must be between 1 and 255");
    }
    if section.fields.contains_key("NavClearance") && mode != Some(LocomotorMode::Ground) {
        reader.report(
            &section.fields["NavClearance"],
            "NavClearance requires a ground locomotor",
        );
    }
    let speed_by_land = reader
        .optional::<LandSpeeds>("SpeedByLand")
        .map_or([1_i64 << 32; 9], |v| v.0);
    let uphill_speed_factor = reader
        .optional::<Fixed>("UphillSpeedFactor")
        .map_or(1_i64 << 32, |v| v.0);
    let downhill_speed_factor = reader
        .optional::<Fixed>("DownhillSpeedFactor")
        .map_or(1_i64 << 32, |v| v.0);
    for (key, factor) in [
        ("UphillSpeedFactor", uphill_speed_factor),
        ("DownhillSpeedFactor", downhill_speed_factor),
    ] {
        if let Some(field) = section.fields.get(key) {
            if factor <= 0 {
                reader.report(field, format!("{key} must be positive"));
            }
            if mode != Some(LocomotorMode::Ground) {
                reader.report(field, format!("{key} requires a ground locomotor"));
            }
            if mode == Some(LocomotorMode::Ground)
                && factor > 0
                && !slope_speed_resolves(
                    speed.unwrap_or(1_i64 << 32),
                    &speed_by_land,
                    surfaces,
                    factor,
                )
            {
                reader.report(
                    field,
                    format!("{key} produces zero speed on a passable terrain"),
                );
            }
        }
    }
    let min_speed_raw = reader.optional::<Fixed>("MinSpeed").map_or(0, |v| v.0);
    let min_speed = min_speed_raw / LOCOMOTOR_SPEED_SCALE;
    let acceleration = reader.optional::<Fixed>("Acceleration").map_or(0, |v| v.0);
    let deceleration = reader.optional::<Fixed>("Deceleration").map_or(0, |v| v.0);
    let slowdown_distance = reader
        .optional::<Fixed>("SlowdownDistance")
        .map_or(0, |v| v.0);
    let corner_arc = reader
        .optional::<CornerArc>("CornerArc")
        .unwrap_or_default();
    let corner_arc_radius = reader
        .optional::<Fixed>("CornerArcRadius")
        .map_or(1_i64 << 31, |v| v.0);
    let sub_cell_slots = reader
        .optional::<SubCellSlots>("SubCellSlots")
        .unwrap_or_default();
    let drag = reader.optional::<Fixed>("Drag").map_or(0, |v| v.0);
    let gravity = reader.optional::<Fixed>("Gravity").map(|v| v.0);
    let max_fall_speed = reader
        .optional::<Fixed>("MaxFallSpeed")
        .map_or(i64::MAX, |v| v.0);
    let homing = reader.optional::<bool>("Homing");
    let preferred_height = reader.optional::<Fixed>("PreferredHeight").map(|v| v.0);
    let lift_rate = reader.optional::<Fixed>("LiftRate").map(|v| v.0);
    let ballistic_aim = reader.optional::<bool>("BallisticAim");
    let initial_aim = reader.optional::<InitialAim>("InitialAim");
    let launch_offset = reader.optional::<Vector3>("LaunchOffset");
    let launch_velocity = reader.optional::<Vector3>("LaunchVelocity").map(|v| v.0);
    let homing_delay = reader.optional::<u32>("HomingDelay");
    let homing_altitude = reader.optional::<Fixed>("HomingAltitude").map(|v| v.0);
    let circling_radius = reader
        .optional::<Fixed>("CirclingRadius")
        .map_or(0, |v| v.0);
    let mut blocked_by_tags: Vec<TagId> = reader.optional("BlockedByTags").unwrap_or_default();
    let blocked_by_terrain = reader.optional("BlockedByTerrain").unwrap_or(false);
    blocked_by_tags.sort_unstable();
    if blocked_by_tags.windows(2).any(|pair| pair[0] == pair[1])
        && let Some(field) = section.fields.get("BlockedByTags")
    {
        reader.report(field, "duplicate BlockedByTags tag".to_owned());
    }
    let vector_mode = matches!(mode, Some(LocomotorMode::Ballistic | LocomotorMode::Flight));
    let ground_mode = matches!(mode, Some(LocomotorMode::Ground));
    let mut invalid = Vec::new();
    if deceleration < 0 || slowdown_distance < 0 {
        invalid.push("ground motion magnitudes must be nonnegative");
    }
    if !(1..=(1_i64 << 31)).contains(&corner_arc_radius) {
        invalid.push("CornerArcRadius must be greater than 0 and at most 0.5 cells");
    }
    if !ground_mode
        && [
            "CornerArc",
            "CornerArcRadius",
            "Deceleration",
            "SlowdownDistance",
        ]
        .iter()
        .any(|key| section.fields.contains_key(*key))
    {
        invalid.push("ground motion fields require a ground locomotor");
    }
    if corner_arc != CornerArc::None && sub_cell_slots != SubCellSlots::One {
        invalid.push("CornerArc requires SubCellSlots=1");
    }
    if blocked_by_tags.len() > MAX_COLLISION_TAGS {
        invalid.push("BlockedByTags must contain at most 8 tags");
    }
    if !(0..=(64_i64 << 32)).contains(&circling_radius)
        || (circling_radius > 0 && mode != Some(LocomotorMode::Flight))
    {
        invalid
            .push("CirclingRadius must be between 0 and 64 and requires Mode=Flight when positive");
    }
    if (ground_mode || mode == Some(LocomotorMode::Teleport))
        && surfaces.0 & (SurfaceMask::GROUND.0 | SurfaceMask::WATER.0) == 0
    {
        invalid.push("ground locomotor requires Ground or Water surface");
    }
    if vector_mode && section.fields.contains_key("SpeedByLand") {
        invalid.push("SpeedByLand requires a ground locomotor");
    }
    if speed_raw.is_some_and(|v| !(1..=MAX_AUTHORED_SPEED).contains(&v) || v / speed_scale == 0) {
        invalid.push("Speed must be greater than 0, at most 100, and resolve to a positive speed");
    }
    if !(0..=(180_i64 << 32)).contains(&angle) {
        invalid.push("MoveWhileTurningAngle must be between 0 and 180 degrees");
    }
    if !(1..=(1_i64 << 32)).contains(&corner_speed_factor) {
        invalid.push("CornerSpeedFactor must be greater than 0 and at most 1");
    }
    if !ground_mode
        && [
            "MoveWhileTurningAngle",
            "CornerSpeedFactor",
            "CarryOverResidual",
        ]
        .iter()
        .any(|key| section.fields.contains_key(*key))
    {
        invalid.push("ground turning fields require a ground locomotor");
    }
    if !(0..=MAX_GROUND_TURN_RAW).contains(&ground_turn_raw) {
        invalid.push("ground TurnRate must be between 0 and 128");
    }
    if !(0..=MAX_AUTHORED_SPEED).contains(&min_speed_raw) {
        invalid.push("MinSpeed must be between 0 and 100");
    }
    if acceleration < 0
        || !(0..=(1_i64 << 32)).contains(&drag)
        || gravity.is_some_and(|v| v < 0)
        || max_fall_speed < 0
        || !(0..=(1_i64 << 32)).contains(&vector_turn)
        || preferred_height.is_some_and(|v| v < 0)
        || lift_rate.is_some_and(|v| v < 0)
        || homing_altitude.is_some_and(|v| v < 0)
    {
        invalid.push("vector motion magnitudes must be nonnegative and Drag/TurnRate at most 1");
    }
    if height.is_some_and(|v| !(0..=(1024_i64 << 32)).contains(&v)) {
        invalid.push("Height must be between 0 and 1024");
    }
    if legacy == Some(LegacyTrajectory::Linear)
        && (height.is_some() || flight_time != 0 || vector_turn != 0)
    {
        invalid.push("Linear does not use Height, FlightTime or TurnRate");
    }
    if legacy == Some(LegacyTrajectory::Guided) && (height.is_some() || flight_time != 0) {
        invalid.push("Guided does not use Height or FlightTime");
    }
    if matches!(
        legacy,
        Some(LegacyTrajectory::Vertical | LegacyTrajectory::Raise)
    ) && (flight_time != 0 || vector_turn != 0)
    {
        invalid.push("Vertical and Raise do not use FlightTime or TurnRate");
    }
    if min_speed_raw > speed_raw.unwrap_or(LOCOMOTOR_SPEED_SCALE << 32) {
        invalid.push("MinSpeed must not exceed Speed");
    }
    if lifetime.is_some_and(|n| !(1..=65535).contains(&n)) {
        invalid.push("Lifetime must be between 1 and 65535; omit it for no timeout on Flight");
    }
    if !(0..=(64_i64 << 32)).contains(&scatter) || flight_time > 65535 {
        invalid.push("invalid Scatter or FlightTime");
    }
    if let Some(field) = section.fields.get("LaunchOffset")
        && mode != Some(LocomotorMode::Ballistic)
    {
        reader.report(field, "LaunchOffset requires Mode=Ballistic");
    }
    if legacy == Some(LegacyTrajectory::Arc)
        && (height.is_none_or(|v| v <= 0)
            || flight_time == 0
            || lifetime.is_some_and(|n| flight_time > n)
            || speed.is_some()
            || vector_turn != 0)
    {
        invalid.push("Arc requires positive Height and FlightTime no greater than Lifetime, without Speed or TurnRate");
    }
    if legacy == Some(LegacyTrajectory::Guided) && vector_turn == 0 {
        invalid.push("Guided requires positive TurnRate");
    }
    if matches!(
        legacy,
        Some(LegacyTrajectory::Vertical | LegacyTrajectory::Raise)
    ) && height.is_none_or(|v| v <= 0)
    {
        invalid.push("Vertical and Raise require positive Height");
    }
    if !vector_mode
        && [
            "Trajectory",
            "Height",
            "FlightTime",
            "Scatter",
            "Lifetime",
            "GroundContact",
            "MinSpeed",
            "Drag",
            "Gravity",
            "MaxFallSpeed",
            "Homing",
            "PreferredHeight",
            "LiftRate",
            "BallisticAim",
            "InitialAim",
            "LaunchVelocity",
            "HomingDelay",
            "HomingAltitude",
            "CirclingRadius",
            "BlockedByTags",
            "BlockedByTerrain",
        ]
        .iter()
        .any(|key| section.fields.contains_key(*key))
    {
        invalid.push("vector motion fields require Mode=Ballistic or Flight");
    }
    if !ground_mode && !vector_mode && section.fields.contains_key("Acceleration") {
        invalid.push("Acceleration requires a ground or vector locomotor");
    }
    for message in invalid {
        reader.errors.push(error(
            &section.location.source,
            &section.location.section,
            section.location.line,
            message,
        ));
    }
    let arc = legacy == Some(LegacyTrajectory::Arc);
    let legacy_height = height.unwrap_or(0);
    let inferred_gravity = if arc && flight_time > 0 {
        ((legacy_height as i128 * 8) / (flight_time as i128 * flight_time as i128))
            .min(i64::MAX as i128) as i64
    } else {
        0
    };
    let climbing = matches!(
        legacy,
        Some(LegacyTrajectory::Raise | LegacyTrajectory::Vertical)
    );
    let vector_motion = vector_mode.then_some(VectorMotionDef {
        circling_radius,
        blocked_by_tags,
        blocked_by_terrain,
        min_speed,
        acceleration,
        drag,
        gravity: gravity.unwrap_or(inferred_gravity),
        max_fall_speed,
        turn_rate: vector_turn,
        homing: homing.unwrap_or(legacy == Some(LegacyTrajectory::Guided) || climbing),
        preferred_height: preferred_height.unwrap_or(0),
        lift_rate: lift_rate.unwrap_or(0),
        ballistic_aim: ballistic_aim.unwrap_or(arc),
        initial_aim: initial_aim.unwrap_or(match legacy {
            Some(LegacyTrajectory::Raise) => InitialAim::None,
            Some(LegacyTrajectory::Vertical) => InitialAim::Horizontal,
            _ => InitialAim::Full,
        }),
        flight_time,
        launch_offset: launch_offset.map_or((0, 0, 0), |v| v.0),
        launch_velocity: launch_velocity.unwrap_or(if climbing {
            (0, 0, speed.unwrap_or(1_i64 << 32))
        } else {
            (0, 0, 0)
        }),
        homing_delay: homing_delay.unwrap_or(u32::from(legacy == Some(LegacyTrajectory::Vertical))),
        homing_altitude: homing_altitude.unwrap_or(if climbing { legacy_height } else { 0 }),
        scatter,
        lifetime,
        ground_contact: ground_contact.unwrap_or(
            if mode == Some(LocomotorMode::Flight)
                && min_speed == 0
                && lift_rate.unwrap_or(0) > 0
                && preferred_height.unwrap_or(0) > 0
            {
                GroundContactPolicy::HoverClamp
            } else {
                GroundContactPolicy::LandToGrid
            },
        ),
    });
    if let Some(profile) = &vector_motion {
        if mode == Some(LocomotorMode::Ballistic)
            && !profile.valid_launch_offset(mode)
            && let Some(field) = section.fields.get("LaunchOffset")
        {
            reader.report(field, "LaunchOffset axes must be between -64 and 64 cells");
        }
        if !profile.valid_ballistic_aim(mode)
            && let Some(field) = section.fields.get("BallisticAim")
        {
            reader.report(field, "BallisticAim requires FlightTime <= Lifetime, or Mode=Ballistic with positive Gravity and Lifetime >= 2");
        }
    }
    LocomotorDef {
        sub_cell_slots,
        mode,
        corner_arc,
        corner_arc_radius,
        acceleration: if ground_mode { acceleration } else { 0 },
        deceleration,
        slowdown_distance,
        speed: speed.or_else(|| {
            matches!(mode, Some(LocomotorMode::Ground | LocomotorMode::Teleport))
                .then_some(1_i64 << 32)
        }),
        surfaces,
        nav_clearance: nav_clearance.clamp(1, 255) as u8,
        speed_by_land,
        uphill_speed_factor,
        downhill_speed_factor,
        turn_rate: ground_turn,
        move_while_turning_angle: ((i128::from(angle.clamp(0, 180_i64 << 32)) * 65536
            + (180_i128 << 32))
            / (360_i128 << 32)) as u16,
        corner_speed_factor,
        carry_over_residual,
        vector_motion,
    }
}
