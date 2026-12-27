// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared deterministic three-dimensional point motion in Q32.32 cells.
use engine_schema::InitialAim;

const ONE: i64 = 1_i64 << 32;

/// Convert horizontal Q32.32 heading to the shared unsigned turn encoding.
pub(crate) fn vector_facing(heading: Vector3, fallback: u16) -> u16 {
    if heading.x == 0 && heading.y == 0 {
        return fallback;
    }
    let origin = super::Position {
        x: super::SimFixed::from_bits(0),
        y: super::SimFixed::from_bits(0),
    };
    let target = super::Position {
        x: super::SimFixed::from_bits(heading.x),
        y: super::SimFixed::from_bits(heading.y),
    };
    super::movement::straight::facing(origin, target)
}

/// Convert the unsigned turn encoding to a fixed-point horizontal unit vector.
pub(crate) fn facing_vector(facing: u16) -> Vector3 {
    let (x, y) = super::spatial::Direction::facing(facing).components();
    direction(Vector3::default(), Vector3 { x, y, z: 0 })
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Vector3 {
    pub x: i64,
    pub y: i64,
    pub z: i64,
}

impl Vector3 {
    pub fn saturating_add(self, rhs: Self) -> Self {
        Self {
            x: self.x.saturating_add(rhs.x),
            y: self.y.saturating_add(rhs.y),
            z: self.z.saturating_add(rhs.z),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct VectorKinematics {
    pub velocity: Vector3,
    pub facing: Vector3,
    pub homing_active: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct VectorState {
    pub position: Vector3,
    pub velocity: Vector3,
    /// Unit direction in Q32.32, independent of speed.
    pub facing: Vector3,
    /// Latches an optional launch gate once the configured threshold is met.
    pub homing_active: bool,
}

impl VectorState {
    pub fn from_pose(pose: super::SpatialPose, motion: VectorKinematics) -> Self {
        Self {
            position: Vector3 {
                x: pose.position.x.to_bits(),
                y: pose.position.y.to_bits(),
                z: pose.z.to_bits(),
            },
            velocity: motion.velocity,
            facing: motion.facing,
            homing_active: motion.homing_active,
        }
    }

    /// Only the descending leg exposes a forward contact probe.
    pub fn descent_probe(self, ascent: Option<engine_schema::Ascent>) -> Option<i64> {
        let length = ascent?.probe;
        (length > 0 && self.homing_active && self.facing.z < 0).then_some(length)
    }

    pub fn kinematics(self) -> VectorKinematics {
        VectorKinematics {
            velocity: self.velocity,
            facing: self.facing,
            homing_active: self.homing_active,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct VectorParams {
    // Lift controls Z independently of the planar arrival test.
    pub planar: bool,
    pub ascent: Option<engine_schema::Ascent>,
    /// Initial horizontal range for the active blended descent.
    pub blend_span: i64,
    /// Cruise speed in cells/tick.
    pub speed_per_tick: i64,
    /// Propelled minimum speed in cells/tick.
    pub min_speed_per_tick: i64,
    /// Propulsion in cells/tick squared, applied before drag.
    pub thrust: i64,
    /// Fraction of velocity removed each frame, in [0, 1].
    pub drag: i64,
    /// Downward acceleration in cells/tick squared.
    pub gravity: i64,
    pub max_fall_speed: i64,
    /// Steering gain used when `rotation` is absent.
    pub steering_gain: i64,
    /// Explicit angular steering step in turn-encoding units.
    pub rotation: Option<u16>,
    pub homing: bool,
    pub preferred_height: i64,
    pub lift_rate: i64,
    pub homing_delay: u32,
    pub homing_altitude: i64,
    pub homing_altitude_enabled: bool,
    pub flight_time: u32,
    pub initial_aim: InitialAim,
}

impl VectorParams {
    pub fn from_locomotor(locomotor: &engine_schema::LocomotorDef) -> Self {
        let profile = locomotor
            .vector_motion
            .as_ref()
            .expect("vector motion profile");
        let rotation = (locomotor.turn_speed > 0).then(|| locomotor.turn_step());
        Self {
            planar: locomotor.response.lookahead.is_some()
                || locomotor.response.departure_fraction.is_some(),
            ascent: profile.launch.ascent,
            blend_span: 0,
            speed_per_tick: locomotor.speed_per_tick.unwrap_or(ONE),
            min_speed_per_tick: profile.min_speed_per_tick,
            thrust: profile.thrust,
            drag: profile.drag,
            gravity: profile.gravity,
            max_fall_speed: profile.max_fall_speed,
            steering_gain: match rotation {
                Some(angle) => facing_vector(angle.min(16384)).y,
                None => profile.steering_gain,
            },
            rotation,
            homing: profile.tracking.enabled(),
            preferred_height: profile.preferred_height,
            lift_rate: profile.lift_rate,
            homing_delay: profile.homing_delay,
            homing_altitude: profile.homing_altitude,
            homing_altitude_enabled: profile.homing_altitude > 0,
            flight_time: profile.flight_time,
            initial_aim: profile.initial_aim,
        }
    }
}

pub(crate) fn valid_locomotor(locomotor: &engine_schema::LocomotorDef) -> bool {
    locomotor.valid_vector_profile()
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct VectorStep {
    pub state: VectorState,
    pub reached: bool,
}

fn clamp(value: i128) -> i64 {
    value.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

// Scale the largest possible three coordinate differences before squaring.
// The upper bound ensures even opposite i64 extremes cannot overflow u128.
fn length(values: [i128; 3]) -> i128 {
    let max = values.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0);
    let shift = if max > (1_u128 << 62) { 3 } else { 0 };
    let scale = 1_u128 << shift;
    let sum = values
        .iter()
        .map(|v| v.unsigned_abs().div_ceil(scale).pow(2))
        .sum::<u128>();
    let root = sum.isqrt();
    ((root + u128::from(root * root != sum)) * scale) as i128
}

pub(crate) fn direction(from: Vector3, to: Vector3) -> Vector3 {
    let delta = [
        i128::from(to.x) - i128::from(from.x),
        i128::from(to.y) - i128::from(from.y),
        i128::from(to.z) - i128::from(from.z),
    ];
    let len = length(delta);
    if len == 0 {
        return Vector3::default();
    }
    Vector3 {
        x: clamp(delta[0] * i128::from(ONE) / len),
        y: clamp(delta[1] * i128::from(ONE) / len),
        z: clamp(delta[2] * i128::from(ONE) / len),
    }
}

/// Minimum-speed continuous arc duration, rounded up to whole integration
/// steps. The launch below solves the discrete velocity for that duration.
pub(crate) fn ballistic_flight_time(
    from: Vector3,
    to: Vector3,
    gravity: i64,
    lifetime: Option<u32>,
    time_scale: i64,
) -> u32 {
    let distance = length([
        i128::from(to.x) - i128::from(from.x),
        i128::from(to.y) - i128::from(from.y),
        i128::from(to.z) - i128::from(from.z),
    ]) as u128;
    // Q32 squared scale keeps the product within u128 even at opposite map extrema.
    let scale_squared = (time_scale as u128).pow(2) >> 32;
    let squared_time = (distance * 2 * scale_squared).div_ceil((gravity as u128) << 32);
    let root = squared_time.isqrt();
    (root + u128::from(root * root != squared_time)).clamp(2, u128::from(lifetime.unwrap_or(65535)))
        as u32
}

pub(crate) fn scale(value: Vector3, factor: i64) -> Vector3 {
    let axis = |v: i64| clamp(i128::from(v) * i128::from(factor) / i128::from(ONE));
    Vector3 {
        x: axis(value.x),
        y: axis(value.y),
        z: axis(value.z),
    }
}

pub(crate) fn magnitude(value: Vector3) -> i64 {
    clamp(length([
        i128::from(value.x),
        i128::from(value.y),
        i128::from(value.z),
    ]))
}

/// Test a finite segment against a point with only fixed-point rounding slack.
/// Each product fits u128 even when two i64 coordinates are at opposite ends.
pub(crate) fn separating(from: Vector3, to: Vector3, old: Vector3, new: Vector3) -> bool {
    let distance = |a: Vector3, b: Vector3| {
        length([
            i128::from(a.x) - i128::from(b.x),
            i128::from(a.y) - i128::from(b.y),
            i128::from(a.z) - i128::from(b.z),
        ])
    };
    distance(to, new) > distance(from, old)
}

/// Closest approach in the target's translating frame. Scale both relative
/// endpoints equally before dot products, keeping the time ratio in Q32.32.
pub(crate) fn passes_within(
    from: Vector3,
    to: Vector3,
    old: Vector3,
    new: Vector3,
    radius: i64,
) -> bool {
    let delta = |a: Vector3, b: Vector3| {
        [
            i128::from(a.x) - i128::from(b.x),
            i128::from(a.y) - i128::from(b.y),
            i128::from(a.z) - i128::from(b.z),
        ]
    };
    let mut start = delta(from, old);
    let mut end = delta(to, new);
    let max = start
        .iter()
        .chain(&end)
        .map(|v| v.unsigned_abs())
        .max()
        .unwrap_or(0);
    let shift = (128 - max.leading_zeros()).saturating_sub(44);
    for v in start.iter_mut().chain(&mut end) {
        *v >>= shift;
    }
    let step = std::array::from_fn::<_, 3, _>(|i| end[i] - start[i]);
    let len = step.iter().map(|x| x * x).sum::<i128>();
    let dot = step.iter().zip(start).map(|(v, x)| -v * x).sum::<i128>();
    let t = ((dot.clamp(0, len) << 32).checked_div(len)).unwrap_or(0);
    let limit = i128::from(radius) >> shift;
    step.iter()
        .zip(start)
        .map(|(v, x)| (x + ((v * t) >> 32)).pow(2))
        .sum::<i128>()
        <= limit * limit
}

fn segment_reaches(from: Vector3, to: Vector3, target: Vector3, tolerance: u128) -> bool {
    let start = [from.x, from.y, from.z];
    let end = [to.x, to.y, to.z];
    let goal = [target.x, target.y, target.z];
    let step = std::array::from_fn::<_, 3, _>(|i| i128::from(end[i]) - i128::from(start[i]));
    let delta = std::array::from_fn::<_, 3, _>(|i| i128::from(goal[i]) - i128::from(start[i]));
    let axis = (0..3)
        .max_by_key(|&i| step[i].unsigned_abs())
        .expect("three axes");
    let span = step[axis].unsigned_abs();
    if span == 0 {
        return delta == [0; 3];
    }
    let along = delta[axis];
    if (along.signum() != 0
        && along.signum() != step[axis].signum()
        && along.unsigned_abs() > tolerance)
        || along.unsigned_abs() > span + tolerance
    {
        return false;
    }
    let limit = span * tolerance;
    (0..3).all(|i| {
        let a = delta[i].unsigned_abs() * span;
        let b = along.unsigned_abs() * step[i].unsigned_abs();
        let same_sign =
            delta[i].signum() * step[axis].signum() == along.signum() * step[i].signum();
        let residual = if same_sign {
            a.abs_diff(b)
        } else {
            a.saturating_add(b)
        };
        residual <= limit
    })
}

/// Initializes a linear or discrete ballistic flight, plus authored launch velocity.
/// Ballistic integration applies gravity before each position update.
pub(crate) fn launch(
    position: Vector3,
    target: Vector3,
    params: VectorParams,
    launch_velocity: Vector3,
) -> VectorState {
    let facing = direction(position, target);
    let velocity = if params.initial_aim == InitialAim::Ballistic && params.flight_time > 0 {
        let t = i128::from(params.flight_time);
        let axis = |a: i64, b: i64| clamp((i128::from(b) - i128::from(a)) / t);
        Vector3 {
            x: axis(position.x, target.x),
            y: axis(position.y, target.y),
            z: clamp(
                i128::from(axis(position.z, target.z)) + i128::from(params.gravity) * (t + 1) / 2,
            ),
        }
    } else {
        let aim = match params.initial_aim {
            InitialAim::None => Vector3::default(),
            InitialAim::Full | InitialAim::Ballistic => facing,
            InitialAim::Horizontal => direction(
                position,
                Vector3 {
                    z: position.z,
                    ..target
                },
            ),
        };
        scale(aim, params.speed_per_tick)
    }
    .saturating_add(launch_velocity);
    let facing = if velocity == Vector3::default() {
        facing
    } else {
        direction(Vector3::default(), velocity)
    };
    VectorState {
        position,
        velocity,
        facing,
        homing_active: false,
    }
}

pub(crate) fn steer(mut heading: Vector3, desired: Vector3, params: &VectorParams) -> Vector3 {
    let rate = params.steering_gain;
    let dot = i128::from(heading.x) * i128::from(desired.x)
        + i128::from(heading.y) * i128::from(desired.y)
        + i128::from(heading.z) * i128::from(desired.z);
    let difference = length([
        i128::from(desired.x) - i128::from(heading.x),
        i128::from(desired.y) - i128::from(heading.y),
        i128::from(desired.z) - i128::from(heading.z),
    ]);
    let (cos, sin, aligned) = if let Some(angle) = params.rotation {
        let trig = facing_vector(angle);
        (trig.x, trig.y, dot >= i128::from(ONE) * i128::from(trig.x))
    } else {
        (ONE, rate, rate == 0 || difference <= i128::from(rate))
    };
    if heading == Vector3::default() || aligned {
        heading = desired;
    } else {
        // Project the desired direction onto the plane perpendicular to
        // the current heading. This keeps turning in the same direction.
        // Antiparallel vectors have no unique plane, so choose one stably.
        let tangent = if dot < -(i128::from(ONE) * i128::from(ONE) * 999 / 1000) {
            if heading.z.unsigned_abs() > heading.x.unsigned_abs().max(heading.y.unsigned_abs()) {
                Vector3 {
                    x: heading.z,
                    y: 0,
                    z: heading.x.saturating_neg(),
                }
            } else {
                Vector3 {
                    x: heading.y.saturating_neg(),
                    y: heading.x,
                    z: 0,
                }
            }
        } else {
            let project = |desired: i64, current: i64| {
                clamp(
                    i128::from(desired)
                        - dot * i128::from(current) / (i128::from(ONE) * i128::from(ONE)),
                )
            };
            Vector3 {
                x: project(desired.x, heading.x),
                y: project(desired.y, heading.y),
                z: project(desired.z, heading.z),
            }
        };
        let tangent = direction(Vector3::default(), tangent);
        heading = direction(
            Vector3::default(),
            scale(heading, cos).saturating_add(scale(tangent, sin)),
        );
    }
    heading
}

pub(crate) fn planar_distance(from: Vector3, to: Vector3) -> i64 {
    clamp(length([
        i128::from(to.x) - i128::from(from.x),
        i128::from(to.y) - i128::from(from.y),
        0,
    ]))
}

fn blended_pitch(start: i64, span: i64, distance: i64, drop: i128) -> i64 {
    // atan2 in the vertical plane uses the same fixed-angle CORDIC as yaw.
    let aim = vector_facing(
        Vector3 {
            x: distance,
            y: clamp(-drop),
            z: 0,
        },
        0,
    );
    let end = i64::from(aim as i16) << 18;
    if span == 0 {
        return end;
    }
    let remaining = i128::from(distance.min(span));
    end + clamp(i128::from(start - end) * remaining / i128::from(span))
}

pub(crate) fn incline(horizontal: Vector3, quarter_turn: i64) -> Vector3 {
    let unit = facing_vector((quarter_turn >> 18) as u16);
    let mut heading = scale(horizontal, unit.x);
    heading.z = unit.y;
    heading
}

/// Computes one step from immutable state; caller commits and emits events.
///
/// Application order is part of the interface:
/// 1. steering and propulsion update facing and speed (`Thrust`, capped by
///    `SpeedPerTick`/`MinSpeedPerTick`, or cruise speed when thrust is zero);
/// 2. `Drag` scales the full velocity vector;
/// 3. `LiftRate` replaces vertical velocity toward `PreferredHeight`;
/// 4. `Gravity` accelerates downward, clamped by `MaxFallSpeed`;
/// 5. facing follows velocity when unguided, then position integrates velocity.
pub(crate) fn step(
    mut state: VectorState,
    params: VectorParams,
    target: Option<Vector3>,
    age: u32,
) -> VectorStep {
    state.homing_active |= params.homing
        && age > params.homing_delay
        && (!params.homing_altitude_enabled || state.position.z >= params.homing_altitude);
    let mut turn_limit = i64::MAX;
    let desired = target.and_then(|target| {
        if let Some(ascent) = params.ascent {
            let level = Vector3 {
                z: state.position.z,
                ..target
            };
            let horizontal = direction(state.position, level);
            let distance = planar_distance(state.position, target);
            let drop = i128::from(state.position.z) - i128::from(target.z);
            let dive = matches!(ascent.descent, engine_schema::Descent::Dive(ratio)
                if i128::from(distance) <= ((drop.max(0) * i128::from(ratio)) >> 32)
                || state.facing.z < 0);
            state.homing_active |= state.position.z >= ascent.height || dive;
            if !state.homing_active {
                // Keep the actual release heading through climb. Only pitch changes.
                if state.velocity == Vector3::default() {
                    let flat = Vector3 {
                        z: 0,
                        ..state.facing
                    };
                    let heading = if flat == Vector3::default() {
                        horizontal
                    } else {
                        direction(Vector3::default(), flat)
                    };
                    state.facing = incline(heading, ascent.pitch);
                }
                return Some(state.facing);
            }
            // Bound azimuth separately: the shortest 3D arc to a target behind
            // the source can pass over the pole and reverse yaw in a single tick.
            // The common steering step still bounds the total angular change.
            let flat = Vector3 {
                z: 0,
                ..state.facing
            };
            let heading = if distance > 0 && flat != Vector3::default() {
                steer(direction(Vector3::default(), flat), horizontal, &params)
            } else {
                horizontal
            };
            if heading != horizontal
                && let Some(angle) = params.rotation
            {
                // A tangent arc of radius d/2 fits even a broadside approach.
                // Bound the chord while yaw is off course to avoid orbiting.
                turn_limit = clamp(
                    (i128::from(distance) * i128::from(facing_vector(angle.div_ceil(2)).y)) >> 32,
                )
                .max(1);
            }
            if ascent.descent == engine_schema::Descent::Blend {
                return Some(incline(
                    heading,
                    blended_pitch(ascent.pitch, params.blend_span, distance, drop),
                ));
            }
            if !dive {
                return Some(heading);
            }
            let descent = direction(state.position, target);
            let run = magnitude(Vector3 { z: 0, ..descent });
            return Some(Vector3 {
                z: descent.z,
                ..scale(heading, run)
            });
        }
        (params.homing && state.homing_active).then(|| direction(state.position, target))
    });
    let active_homing = desired.is_some();
    if let Some(desired) = desired {
        state.facing = steer(state.facing, desired, &params);
        let current = magnitude(state.velocity);
        let speed = if params.thrust == 0 {
            if params.speed_per_tick > 0 {
                params.speed_per_tick
            } else {
                current
            }
        } else {
            current
                .saturating_add(params.thrust)
                .min(params.speed_per_tick.max(params.min_speed_per_tick))
        }
        .min(turn_limit)
        .max(params.min_speed_per_tick);
        state.velocity = scale(state.facing, speed);
    } else if params.thrust > 0 && params.speed_per_tick > 0 {
        let current = magnitude(state.velocity);
        let speed = current
            .saturating_add(params.thrust)
            .min(params.speed_per_tick)
            .max(params.min_speed_per_tick);
        let heading = if state.velocity == Vector3::default() {
            state.facing
        } else {
            direction(Vector3::default(), state.velocity)
        };
        state.velocity = scale(heading, speed);
    }
    // MinSpeedPerTick bounds propelled speed before the independent drag, lift and
    // gravity operations. Those effects can reduce the final velocity.
    if params.drag > 0 {
        state.velocity = scale(state.velocity, ONE.saturating_sub(params.drag).max(0));
    }
    if params.lift_rate > 0 {
        let difference = i128::from(params.preferred_height) - i128::from(state.position.z);
        let lift =
            clamp(difference.clamp(-i128::from(params.lift_rate), i128::from(params.lift_rate)));
        state.velocity.z = lift;
    }
    state.velocity.z = state
        .velocity
        .z
        .saturating_sub(params.gravity)
        .max(params.max_fall_speed.saturating_neg());
    if (!active_homing || target.is_none())
        && (state.velocity.x != 0
            || state.velocity.y != 0
            || !params.homing && state.velocity.z != 0)
    {
        state.facing = direction(Vector3::default(), state.velocity);
    }
    let previous = state.position;
    state.position = state.position.saturating_add(state.velocity);
    // The velocity and ballistic initialization each truncate at most a
    // handful of raw Q32.32 units per frame; no geometric hit radius is added.
    let tolerance = u128::from(age.min(65535)) * 3 + 4;
    let reached = target.is_some_and(|target| {
        let project = |v: Vector3| {
            if params.planar {
                Vector3 { z: 0, ..v }
            } else {
                v
            }
        };
        // A descending tip within its remaining physical reach terminates
        // at the aim point. The common sweep checks the entire final segment
        // first, including any intervening support or tagged obstruction.
        let probe_reaches = state.descent_probe(params.ascent).is_some_and(|reach| {
            passes_within(previous, state.position, target, target, reach)
                && !separating(previous, state.position, target, target)
        });
        if probe_reaches
            || segment_reaches(
                project(previous),
                project(state.position),
                project(target),
                tolerance,
            )
        {
            state.position = if params.planar {
                Vector3 {
                    z: state.position.z,
                    ..target
                }
            } else {
                target
            };
            true
        } else {
            false
        }
    });
    VectorStep { state, reached }
}

#[cfg(test)]
mod tests;
