// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compile locomotor and vector fields into orthogonal controller data.

use super::super::error;
use super::super::parse::{Fixed, Index, Parse, Reader, call};
use super::super::terrain::{LandSpeeds, SurfaceMask};
use super::super::typed::{
    CornerArc, DEFAULT_BRAKE_FLOOR, FlightGuidance, FlightPolicy, GroundContactPolicy, InitialAim,
    LocomotorDef, LocomotorMode, MAX_COLLISION_TAGS, MAX_SPEED_PER_TICK, MAX_TURN_SPEED, Tracking,
    VectorMotionDef, slope_speed_resolves,
};
use crate::TagId;

mod response;
const ONE: i64 = 1_i64 << 32;
const MIN_VECTOR_TURN_STEP: i64 = 1_i64 << 16;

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
    let vector_mode = matches!(mode, Some(LocomotorMode::Ballistic | LocomotorMode::Flight));
    let ground_mode = matches!(mode, Some(LocomotorMode::Ground));
    if mode == Some(LocomotorMode::Teleport) {
        for key in [
            "SpeedPerTick",
            "MinSpeedPerTick",
            "TurnSpeed",
            "SteeringGain",
        ] {
            if let Some(f) = section.fields.get(key) {
                reader.report(f, format!("{key} does not apply to Mode=Teleport"));
            }
        }
    }
    let speed_per_tick = reader.optional::<Fixed>("SpeedPerTick").map(|v| v.0);
    let min_speed_per_tick = reader
        .optional::<Fixed>("MinSpeedPerTick")
        .map_or(0, |v| v.0);
    let thrust = reader.optional::<Fixed>("Thrust").map_or(0, |v| v.0);
    let accel_fraction = reader.optional::<Fixed>("AccelFraction").map_or(0, |v| v.0);
    let brake_fraction = reader.optional::<Fixed>("BrakeFraction").map_or(0, |v| v.0);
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
        "RaiseRate",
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
            raise_rate: reader.optional::<Fixed>("RaiseRate").map_or(0, |v| v.0),
        })
    } else {
        None
    };
    let mirror_burst = reader.optional::<bool>("MirrorBurst").unwrap_or(false);
    let scatter = reader.optional::<Fixed>("Scatter").map_or(0, |v| v.0);
    let lifetime = reader
        .optional::<u32>("Lifetime")
        .or_else(|| (mode == Some(LocomotorMode::Ballistic)).then_some(3600));
    let bounce_count = reader.optional::<u8>("Bounce.Count").unwrap_or(0);
    let bounce_restitution = reader
        .optional::<Fixed>("Bounce.Restitution")
        .map_or(1_i64 << 32, |v| v.0);
    let bounce_loss = reader.optional::<Fixed>("Bounce.Loss").map_or(0, |v| v.0);
    let bounce_min_speed = reader
        .optional::<Fixed>("Bounce.MinSpeed")
        .map_or(0, |v| v.0);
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
    let turn_speed_key = section.fields.contains_key("TurnSpeed");
    let steering_key = section.fields.contains_key("SteeringGain");
    let turn_speed_raw = reader.optional::<Fixed>("TurnSpeed").map(|v| v.0);
    let steering_gain = reader.optional::<Fixed>("SteeringGain").map_or(0, |v| v.0);
    let turn_speed = if vector_mode {
        turn_speed_raw.unwrap_or(0)
    } else {
        turn_speed_raw.unwrap_or(MAX_TURN_SPEED)
    };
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
    if section.fields.contains_key("NavClearance")
        && !matches!(mode, Some(LocomotorMode::Ground | LocomotorMode::Teleport))
    {
        reader.report(
            &section.fields["NavClearance"],
            "NavClearance requires Ground or Teleport",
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
                    speed_per_tick.unwrap_or(ONE),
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
    let mut invalid = Vec::new();
    if !matches!(mode, Some(LocomotorMode::Ground | LocomotorMode::Teleport))
        && section.fields.contains_key("Surfaces")
    {
        invalid.push("Surfaces requires a ground or teleport locomotor");
    }
    if turn_speed_key && steering_key {
        invalid.push("TurnSpeed and SteeringGain are mutually exclusive");
    }
    if steering_key && !vector_mode {
        invalid.push("SteeringGain requires Mode=Ballistic or Flight");
    }
    if turn_speed_key {
        if vector_mode && !(MIN_VECTOR_TURN_STEP..=MAX_TURN_SPEED).contains(&turn_speed) {
            invalid.push("vector TurnSpeed must be between 1/65536 and 1/2 revolution per tick");
        } else if !(0..=MAX_TURN_SPEED).contains(&turn_speed) {
            invalid.push("TurnSpeed must be between 0 and 1/2 revolution per tick");
        }
    }
    if !(0..=ONE).contains(&steering_gain) {
        invalid.push("SteeringGain must be between 0 and 1");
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

    if !(0..=ONE).contains(&accel_fraction) || !(0..=ONE).contains(&brake_fraction) {
        invalid.push("AccelFraction and BrakeFraction must be between 0 and 1");
    }
    if slowdown_distance < 0 {
        invalid.push("SlowdownDistance must be nonnegative");
    }
    if !(1..=(1_i64 << 31)).contains(&corner_arc_radius) {
        invalid.push("CornerArcRadius must be greater than 0 and at most 0.5 cells");
    }
    if !ground_mode
        && [
            "AccelFraction",
            "BrakeFraction",
            "CornerArc",
            "CornerArcRadius",
            "CornerArcCut",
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
    if mode != Some(LocomotorMode::Ground) && section.fields.contains_key("SpeedByLand") {
        invalid.push("SpeedByLand requires Mode=Ground");
    }
    if speed_per_tick.is_some_and(|v| !(1..=MAX_SPEED_PER_TICK).contains(&v)) {
        invalid.push("SpeedPerTick must be greater than 0 and at most 1.5625 cells/tick");
    }
    if !(0..=MAX_SPEED_PER_TICK).contains(&min_speed_per_tick) {
        invalid.push("MinSpeedPerTick must be between 0 and 1.5625 cells/tick");
    }
    if min_speed_per_tick > speed_per_tick.unwrap_or(ONE) {
        invalid.push("MinSpeedPerTick must not exceed SpeedPerTick");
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
    if thrust < 0 {
        invalid.push("Thrust must be nonnegative");
    }
    if !(0..=ONE).contains(&drag)
        || gravity.is_some_and(|v| v < 0)
        || max_fall_speed < 0
        || preferred_height.is_some_and(|v| v < 0)
        || lift_rate.is_some_and(|v| v < 0)
        || homing_altitude.is_some_and(|v| v < 0)
    {
        invalid.push("vector motion magnitudes must be nonnegative and Drag at most 1");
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
    if lifetime.is_some_and(|n| !(1..=65535).contains(&n)) {
        invalid.push("Lifetime must be between 1 and 65535; omit it for no timeout on Flight");
    }
    if !(0..=(64_i64 << 32)).contains(&scatter) || flight_time > 65535 {
        invalid.push("invalid Scatter or FlightTime");
    }
    if bounce_count > 16
        || !(0..=1_i64 << 32).contains(&bounce_restitution)
        || bounce_loss < 0
        || bounce_min_speed < 0
    {
        invalid.push(
            "Bounce.Count must be 0..16, Restitution in [0,1], Loss and MinSpeed nonnegative",
        );
    }
    if bounce_count == 0
        && ["Bounce.Restitution", "Bounce.Loss", "Bounce.MinSpeed"]
            .iter()
            .any(|k| section.fields.contains_key(*k))
    {
        invalid.push("bounce response requires positive Bounce.Count");
    }
    if bounce_count > 0 && mode != Some(LocomotorMode::Ballistic) {
        invalid.push("Bounce.Count requires Mode=Ballistic");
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
            "Bounce.Count",
            "Bounce.Restitution",
            "Bounce.Loss",
            "Bounce.MinSpeed",
            "GroundContact",
            "LandingRadius",
            "MinSpeedPerTick",
            "Thrust",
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
        min_speed_per_tick,
        thrust,
        drag,
        gravity: gravity.unwrap_or(0),
        max_fall_speed,
        steering_gain,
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
        bounce_count,
        bounce_restitution,
        bounce_loss,
        bounce_min_speed,
        landing_radius: landing_radius as u8,
        flight,
        ground_contact: ground_contact.unwrap_or(
            if mode == Some(LocomotorMode::Flight)
                && min_speed_per_tick == 0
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
            reader.report(
                field,
                "LaunchOffset requires horizontal offsets within ±64 and height within ±128 cells",
            );
        }
        if !profile.valid_contact(mode)
            && let Some(field) = section.fields.get("GroundContact")
        {
            reader.report(field, "LandWhenIdle requires Flight with positive PreferredHeight and LiftRate and zero MinSpeedPerTick and CirclingRadius");
        }
        if !profile.valid_ballistic_aim(mode)
            && let Some(field) = section.fields.get("InitialAim")
        {
            reader.report(field, "InitialAim=Ballistic requires FlightTime <= Lifetime, or Mode=Ballistic with positive Gravity and Lifetime >= 2");
        }
    }
    let response = response::compile(reader, mode, vector_motion.as_ref());
    LocomotorDef {
        mode,
        response,
        corner_arc,
        corner_arc_radius,
        accel_fraction: if ground_mode { accel_fraction } else { 0 },
        brake_fraction: if ground_mode { brake_fraction } else { 0 },
        slowdown_distance,
        brake_floor,
        speed_per_tick: speed_per_tick.or_else(|| {
            matches!(mode, Some(LocomotorMode::Ground | LocomotorMode::Teleport)).then_some(ONE)
        }),
        surfaces,
        nav_clearance: nav_clearance.clamp(1, 255) as u8,
        speed_by_land,
        uphill_speed_factor,
        downhill_speed_factor,
        turn_speed,
        move_while_turning_angle: ((i128::from(angle.clamp(0, 180_i64 << 32)) * 65536
            + (180_i128 << 32))
            / (360_i128 << 32)) as u16,
        corner_speed_factor,
        vector_motion,
    }
}
