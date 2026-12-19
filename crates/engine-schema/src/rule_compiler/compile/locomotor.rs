// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compile locomotor and vector fields into orthogonal controller data.

use super::super::error;
use super::super::parse::{Fixed, Index, Parse, Reader, call};
use super::super::terrain::{LandSpeeds, SurfaceMask};
use super::super::typed::{
    CornerArc, DEFAULT_BRAKE_FLOOR, FlightGuidance, FlightPolicy, GroundContactPolicy, InitialAim,
    LOCOMOTOR_SPEED_SCALE, LocomotorDef, LocomotorMode, MAX_AUTHORED_SPEED, MAX_COLLISION_TAGS,
    Tracking, VectorMotionDef, VectorTurn, slope_speed_resolves,
};
use crate::TagId;

const MAX_GROUND_TURN_RAW: i64 = 128_i64 << 32;
const GROUND_TURN_SCALE: i128 = 256;

impl Parse for InitialAim {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        match s.trim() {
            "None" => Ok(Self::None),
            "Full" => Ok(Self::Full),
            "Horizontal" => Ok(Self::Horizontal),
            "Ballistic" => Ok(Self::Ballistic),
            _ => Err(format!("invalid InitialAim {s}")),
        }
    }
}
#[derive(PartialEq)]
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
    let mode = reader.required("Mode");
    if mode == Some(LocomotorMode::Teleport) {
        for key in ["Speed", "TurnRate"] {
            if let Some(f) = section.fields.get(key) {
                reader.report(f, format!("{key} does not apply to Mode=Teleport"));
            }
        }
    }
    let speed_raw = reader.optional::<Fixed>("Speed").map(|v| v.0);
    let speed_scale = LOCOMOTOR_SPEED_SCALE;
    let speed = speed_raw.map(|value| value / speed_scale);
    let flight_time = reader.optional::<u32>("FlightTime").unwrap_or(0);
    let arc_time_scale = reader
        .optional::<Fixed>("ArcTimeScale")
        .map_or(1_i64 << 32, |v| v.0);
    let lead_factor = reader.optional::<Fixed>("LeadFactor").map_or(0, |v| v.0);
    let launch_pivot = reader.optional::<Fixed>("LaunchPivot").map_or(0, |v| v.0);
    let link = reader.optional::<super::super::DataLinkId>("LaunchLink");
    let delay = reader.optional::<u16>("LaunchDelay");
    let ascent = if [
        "ClimbHeight",
        "ClimbPitch",
        "RestPitch",
        "TiltDelay",
        "DescentRatio",
    ]
    .iter()
    .any(|key| section.fields.contains_key(*key))
    {
        let height = reader.required::<Fixed>("ClimbHeight").map_or(0, |v| v.0);
        let pitch = reader.required::<Fixed>("ClimbPitch").map_or(0, |v| v.0);
        Some(super::super::Ascent {
            height,
            pitch,
            rest: reader.optional::<Fixed>("RestPitch").map_or(pitch, |v| v.0),
            wait: reader.optional("TiltDelay").unwrap_or(0),
            descent: reader
                .optional::<Fixed>("DescentRatio")
                .map_or(1 << 32, |v| v.0),
        })
    } else {
        None
    };
    let mirror_burst = reader.optional::<bool>("MirrorBurst").unwrap_or(false);
    let scatter = reader.optional::<Fixed>("Scatter").map_or(0, |v| v.0);
    let lifetime = reader
        .optional::<u32>("Lifetime")
        .or_else(|| (mode == Some(LocomotorMode::Ballistic)).then_some(3600));
    let brake_floor = reader
        .optional::<Fixed>("BrakeFloor")
        .map_or(DEFAULT_BRAKE_FLOOR, |v| v.0);
    let landing_radius = reader.optional::<u16>("LandingRadius").unwrap_or(4);
    let defaults = FlightPolicy::default();
    let flight = FlightPolicy {
        guidance: reader
            .optional("FlightGuidance")
            .unwrap_or(defaults.guidance),
        approach_tolerance: reader
            .optional::<Fixed>("ApproachTolerance")
            .map_or(defaults.approach_tolerance, |x| x.0),
        approach_alignment: reader
            .optional::<Fixed>("ApproachAlignment")
            .map_or(defaults.approach_alignment, |x| x.0),
        reentry_distance: reader
            .optional::<Fixed>("ReentryDistance")
            .map_or(defaults.reentry_distance, |x| x.0),
        reentry_alignment: reader
            .optional::<Fixed>("ReentryAlignment")
            .map_or(defaults.reentry_alignment, |x| x.0),
    };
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
    let cut = reader.optional::<Fixed>("CornerArcCut");
    let corner_arc_radius = reader
        .optional::<Fixed>("CornerArcRadius")
        .map_or(1_i64 << 31, |v| v.0);

    let drag = reader.optional::<Fixed>("Drag").map_or(0, |v| v.0);
    let gravity = reader.optional::<Fixed>("Gravity").map(|v| v.0);
    let max_fall_speed = reader
        .optional::<Fixed>("MaxFallSpeed")
        .map_or(i64::MAX, |v| v.0);
    let homing = reader.optional::<bool>("Homing");
    let preferred_height = reader.optional::<Fixed>("PreferredHeight").map(|v| v.0);
    let lift_rate = reader.optional::<Fixed>("LiftRate").map(|v| v.0);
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
    let terrain_step = reader.optional::<u16>("TerrainStep").unwrap_or(0);
    blocked_by_tags.sort_unstable();
    if blocked_by_tags.windows(2).any(|pair| pair[0] == pair[1])
        && let Some(field) = section.fields.get("BlockedByTags")
    {
        reader.report(field, "duplicate BlockedByTags tag".to_owned());
    }
    let vector_mode = matches!(mode, Some(LocomotorMode::Ballistic | LocomotorMode::Flight));
    let ground_mode = matches!(mode, Some(LocomotorMode::Ground));
    let mut invalid = Vec::new();
    let angular = reader.optional::<bool>("AngularTurns");
    if angular.is_some() && !vector_mode
        || angular == Some(true) && !(65536..=1_i64 << 31).contains(&vector_turn)
    {
        invalid.push("AngularTurns requires vector motion and a TurnRate of 1/65536 to 1/2 revolution per tick");
    }
    let tracking = if [
        "ReachTolerance",
        "PassRadius",
        "GroundReachDelay",
        "ExpireOnTargetLoss",
    ]
    .iter()
    .any(|key| section.fields.contains_key(*key))
    {
        let policy = Tracking::Intercept {
            radius: reader
                .optional::<Fixed>("ReachTolerance")
                .map_or(0, |v| v.0),
            pass_radius: reader.optional::<Fixed>("PassRadius").map_or(0, |v| v.0),
            delay: reader.optional::<u16>("GroundReachDelay").unwrap_or(0),
            expire_on_loss: reader
                .optional::<bool>("ExpireOnTargetLoss")
                .unwrap_or(false),
        };
        if homing != Some(true) || !policy.valid(mode) {
            invalid.push("intercept requires Mode=Ballistic, Homing=yes and positive ReachTolerance or PassRadius up to 64 (PassRadius >= ReachTolerance), or ExpireOnTargetLoss=yes");
        }
        policy
    } else if homing == Some(true) {
        Tracking::Follow
    } else {
        Tracking::Fixed
    };
    if !(1..=1_i64 << 32).contains(&brake_floor) {
        invalid.push("BrakeFloor requires (0,1]");
    }
    if landing_radius > 16 {
        invalid.push("LandingRadius requires 0..=16");
    }
    if mode != Some(LocomotorMode::Flight) && section.fields.contains_key("FlightGuidance") {
        invalid.push("FlightGuidance requires Mode=Flight");
    }
    if !flight.valid(mode)
        || (flight.guidance != FlightGuidance::Course
            && [
                "ApproachTolerance",
                "ApproachAlignment",
                "ReentryDistance",
                "ReentryAlignment",
            ]
            .iter()
            .any(|key| section.fields.contains_key(*key)))
    {
        invalid.push("FlightGuidance=Course requires ApproachTolerance in 0..64, ReentryDistance in (0,64] and alignment in 0..1");
    }
    if terrain_step > 0 && !blocked_by_terrain {
        invalid.push("TerrainStep requires BlockedByTerrain=yes");
    }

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
            "CornerArcCut",
            "Deceleration",
            "SlowdownDistance",
            "BrakeFloor",
        ]
        .iter()
        .any(|key| section.fields.contains_key(*key))
    {
        invalid.push("ground motion fields require a ground locomotor");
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
        && ["MoveWhileTurningAngle", "CornerSpeedFactor"]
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
    let corner_arc = if let Some(value) = cut {
        if corner_arc != CornerArc::CellArc || !(1..1_i64 << 32).contains(&value.0) {
            invalid.push("CornerArcCut requires CellArc and a fraction strictly between 0 and 1");
        }
        CornerArc::Cut(value.0)
    } else {
        corner_arc
    };
    if section.fields.contains_key("CornerArcRadius") && corner_arc == CornerArc::None {
        invalid.push("CornerArcRadius requires CornerArc=CellArc");
    }
    if section.fields.contains_key("FlightTime")
        && (initial_aim != Some(InitialAim::Ballistic) || flight_time == 0)
    {
        invalid.push("positive FlightTime requires InitialAim=Ballistic");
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
    for key in [
        "ArcTimeScale",
        "LeadFactor",
        "LaunchPivot",
        "MirrorBurst",
        "LaunchLink",
        "LaunchDelay",
        "ClimbHeight",
        "ClimbPitch",
        "RestPitch",
        "TiltDelay",
        "DescentRatio",
        "TerrainStep",
    ] {
        if let Some(field) = section.fields.get(key) {
            if mode != Some(LocomotorMode::Ballistic) {
                reader.report(field, format!("{key} requires Mode=Ballistic"));
            } else if matches!(key, "ArcTimeScale" | "LeadFactor")
                && (initial_aim != Some(InitialAim::Ballistic) || flight_time != 0)
            {
                reader.report(
                    field,
                    "ArcTimeScale and LeadFactor require automatic InitialAim=Ballistic",
                );
            }
        }
    }
    if !(1..=(4_i64 << 32)).contains(&arc_time_scale) {
        invalid.push("ArcTimeScale requires (0,4]");
    }
    if !(0..=1_i64 << 32).contains(&lead_factor) || (lead_factor > 0 && homing == Some(true)) {
        invalid.push("LeadFactor requires [0,1] and point guidance");
    }
    if launch_pivot.unsigned_abs() > 64_u64 << 32 {
        invalid.push("LaunchPivot must be between -64 and 64 cells");
    }
    if !vector_mode
        && [
            "FlightTime",
            "Scatter",
            "Lifetime",
            "GroundContact",
            "LandingRadius",
            "MinSpeed",
            "Drag",
            "Gravity",
            "MaxFallSpeed",
            "Homing",
            "PreferredHeight",
            "LiftRate",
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
    if link.is_some() != delay.is_some()
        && let Some(field) = section
            .fields
            .get("LaunchLink")
            .or_else(|| section.fields.get("LaunchDelay"))
    {
        reader.report(
            field,
            "LaunchLink and LaunchDelay must be declared together",
        );
    }
    let vector_motion = vector_mode.then_some(VectorMotionDef {
        circling_radius,
        blocked_by_tags,
        blocked_by_terrain,
        min_speed,
        acceleration,
        drag,
        gravity: gravity.unwrap_or(0),
        max_fall_speed,
        turn_rate: if angular == Some(true) {
            VectorTurn::Angle((vector_turn >> 16) as u16)
        } else {
            VectorTurn::Gain(vector_turn)
        },
        tracking,
        preferred_height: preferred_height.unwrap_or(0),
        lift_rate: lift_rate.unwrap_or(0),
        initial_aim: initial_aim.unwrap_or(InitialAim::Full),
        flight_time,
        arc_time_scale,
        lead_factor,
        launch_pivot,
        terrain_step,
        launch: super::super::LaunchPolicy {
            mirror: mirror_burst,
            ascent,
            hold: link.zip(delay),
        },
        launch_offset: launch_offset.map_or((0, 0, 0), |v| v.0),
        launch_velocity: launch_velocity.unwrap_or((0, 0, 0)),
        homing_delay: homing_delay.unwrap_or(0),
        homing_altitude: homing_altitude.unwrap_or(0),
        scatter,
        lifetime,
        landing_radius: landing_radius as u8,
        flight,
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
        if !profile.valid_contact(mode)
            && let Some(field) = section.fields.get("GroundContact")
        {
            reader.report(field, "LandWhenIdle requires Flight with positive PreferredHeight and LiftRate and zero MinSpeed and CirclingRadius");
        }
        if !profile.valid_ballistic_aim(mode)
            && let Some(field) = section.fields.get("InitialAim")
        {
            reader.report(field, "InitialAim=Ballistic requires FlightTime <= Lifetime, or Mode=Ballistic with positive Gravity and Lifetime >= 2");
        }
    }
    LocomotorDef {
        mode,
        corner_arc,
        corner_arc_radius,
        acceleration: if ground_mode { acceleration } else { 0 },
        deceleration,
        slowdown_distance,
        brake_floor,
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

        vector_motion,
    }
}
