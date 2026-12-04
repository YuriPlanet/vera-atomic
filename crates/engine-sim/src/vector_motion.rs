// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared deterministic three-dimensional point motion in Q32.32 cells.
use engine_schema::InitialAim;

const ONE: i64 = 1_i64 << 32;

/// Convert horizontal Q32.32 heading to the shared unsigned turn encoding.
pub(super) fn vector_facing(heading: Vector3, fallback: u16) -> u16 {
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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Vector3 {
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
pub(super) struct VectorKinematics {
    pub velocity: Vector3,
    pub facing: Vector3,
    pub homing_active: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct VectorState {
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

    pub fn kinematics(self) -> VectorKinematics {
        VectorKinematics {
            velocity: self.velocity,
            facing: self.facing,
            homing_active: self.homing_active,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct VectorParams {
    pub speed: i64,
    pub min_speed: i64,
    pub acceleration: i64,
    /// Fraction of velocity removed each frame, in [0, 1].
    pub drag: i64,
    pub gravity: i64,
    pub max_fall_speed: i64,
    pub turn_rate: i64,
    pub homing: bool,
    pub preferred_height: i64,
    pub lift_rate: i64,
    pub homing_delay: u32,
    pub homing_altitude: i64,
    pub homing_altitude_enabled: bool,
    pub ballistic_aim: bool,
    pub flight_time: u32,
    pub initial_aim: InitialAim,
}

impl VectorParams {
    pub fn from_locomotor(locomotor: &engine_schema::LocomotorDef) -> Self {
        let profile = locomotor
            .vector_motion
            .as_ref()
            .expect("vector motion profile");
        Self {
            speed: locomotor.speed.unwrap_or(ONE),
            min_speed: profile.min_speed,
            acceleration: profile.acceleration,
            drag: profile.drag,
            gravity: profile.gravity,
            max_fall_speed: profile.max_fall_speed,
            turn_rate: profile.turn_rate,
            homing: profile.homing,
            preferred_height: profile.preferred_height,
            lift_rate: profile.lift_rate,
            homing_delay: profile.homing_delay,
            homing_altitude: profile.homing_altitude,
            homing_altitude_enabled: profile.homing_altitude > 0,
            ballistic_aim: profile.ballistic_aim,
            flight_time: profile.flight_time,
            initial_aim: profile.initial_aim,
        }
    }
}

pub(super) fn valid_locomotor(locomotor: &engine_schema::LocomotorDef) -> bool {
    let Some(profile) = &locomotor.vector_motion else {
        return false;
    };
    locomotor
        .speed
        .is_none_or(|speed| (1..=ONE).contains(&speed))
        && profile.blocked_by_tags.len() <= engine_schema::MAX_COLLISION_TAGS
        && (0..=(64_i64 << 32)).contains(&profile.circling_radius)
        && (profile.circling_radius == 0
            || locomotor.mode == Some(engine_schema::LocomotorMode::Flight))
        && (0..=(64_i64 << 32)).contains(&profile.scatter)
        && (1..=65535).contains(&profile.lifetime)
        && (0..=ONE).contains(&profile.drag)
        && profile.gravity >= 0
        && profile.max_fall_speed >= 0
        && profile.min_speed >= 0
        && profile.min_speed <= locomotor.speed.unwrap_or(ONE)
        && profile.acceleration >= 0
        && (0..=ONE).contains(&profile.turn_rate)
        && profile.lift_rate >= 0
        && profile.preferred_height >= 0
        && profile.homing_altitude >= 0
        && (!profile.ballistic_aim || (1..=profile.lifetime).contains(&profile.flight_time))
}

#[derive(Clone, Copy, Debug)]
pub(super) struct VectorStep {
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

pub(super) fn direction(from: Vector3, to: Vector3) -> Vector3 {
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

fn scale(value: Vector3, factor: i64) -> Vector3 {
    let axis = |v: i64| clamp(i128::from(v) * i128::from(factor) / i128::from(ONE));
    Vector3 {
        x: axis(value.x),
        y: axis(value.y),
        z: axis(value.z),
    }
}

fn magnitude(value: Vector3) -> i64 {
    clamp(length([
        i128::from(value.x),
        i128::from(value.y),
        i128::from(value.z),
    ]))
}

/// Test a finite segment against a point with only fixed-point rounding slack.
/// Each product fits u128 even when two i64 coordinates are at opposite ends.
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
pub(super) fn launch(
    position: Vector3,
    target: Vector3,
    params: VectorParams,
    launch_velocity: Vector3,
) -> VectorState {
    let facing = direction(position, target);
    let velocity = if params.ballistic_aim && params.flight_time > 0 {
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
            InitialAim::Full => facing,
            InitialAim::Horizontal => direction(
                position,
                Vector3 {
                    z: position.z,
                    ..target
                },
            ),
        };
        scale(aim, params.speed)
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

/// Computes one step from immutable state; caller commits and emits events.
pub(super) fn step(
    mut state: VectorState,
    params: VectorParams,
    target: Option<Vector3>,
    age: u32,
) -> VectorStep {
    state.homing_active |= params.homing
        && age > params.homing_delay
        && (!params.homing_altitude_enabled || state.position.z >= params.homing_altitude);
    let active_homing = params.homing && state.homing_active;
    if active_homing && let Some(target) = target {
        let desired = direction(state.position, target);
        let dot = i128::from(state.facing.x) * i128::from(desired.x)
            + i128::from(state.facing.y) * i128::from(desired.y)
            + i128::from(state.facing.z) * i128::from(desired.z);
        let difference = length([
            i128::from(desired.x) - i128::from(state.facing.x),
            i128::from(desired.y) - i128::from(state.facing.y),
            i128::from(desired.z) - i128::from(state.facing.z),
        ]);
        if params.turn_rate == 0
            || state.facing == Vector3::default()
            || difference <= i128::from(params.turn_rate)
        {
            state.facing = desired;
        } else {
            // Project the desired direction onto the plane perpendicular to
            // the current heading. This keeps turning in the same direction.
            // Antiparallel vectors have no unique plane, so choose one stably.
            let tangent = if dot < -(i128::from(ONE) * i128::from(ONE) * 999 / 1000) {
                if state.facing.z.unsigned_abs()
                    > state
                        .facing
                        .x
                        .unsigned_abs()
                        .max(state.facing.y.unsigned_abs())
                {
                    Vector3 {
                        x: state.facing.z,
                        y: 0,
                        z: state.facing.x.saturating_neg(),
                    }
                } else {
                    Vector3 {
                        x: state.facing.y.saturating_neg(),
                        y: state.facing.x,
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
                    x: project(desired.x, state.facing.x),
                    y: project(desired.y, state.facing.y),
                    z: project(desired.z, state.facing.z),
                }
            };
            let tangent = direction(Vector3::default(), tangent);
            state.facing = direction(
                Vector3::default(),
                state
                    .facing
                    .saturating_add(scale(tangent, params.turn_rate)),
            );
        }
        let current = magnitude(state.velocity);
        let speed = if params.acceleration == 0 {
            if params.speed > 0 {
                params.speed
            } else {
                current
            }
        } else {
            current
                .saturating_add(params.acceleration)
                .min(params.speed.max(params.min_speed))
        }
        .max(params.min_speed);
        state.velocity = scale(state.facing, speed);
    } else if params.acceleration > 0 && params.speed > 0 {
        let current = magnitude(state.velocity);
        let speed = current
            .saturating_add(params.acceleration)
            .min(params.speed)
            .max(params.min_speed);
        state.velocity = scale(direction(Vector3::default(), state.velocity), speed);
    }
    // MinSpeed bounds propelled speed before the independent drag, lift and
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
    if (!active_homing || target.is_none()) && state.velocity != Vector3::default() {
        state.facing = direction(Vector3::default(), state.velocity);
    }
    let previous = state.position;
    state.position = state.position.saturating_add(state.velocity);
    // The velocity and ballistic initialization each truncate at most a
    // handful of raw Q32.32 units per frame; no geometric hit radius is added.
    let tolerance = u128::from(age.min(65535)) * 3 + 4;
    let reached = target.is_some_and(|target| {
        if segment_reaches(previous, state.position, target, tolerance) {
            state.position = target;
            true
        } else {
            false
        }
    });
    VectorStep { state, reached }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pose_conversion_preserves_fixed_bits_and_kinematics() {
        let pose = crate::SpatialPose {
            position: crate::Position {
                x: crate::SimFixed::from_bits(i64::MIN),
                y: crate::SimFixed::from_bits(i64::MAX),
            },
            z: crate::SimFixed::from_bits(-1),
            layer: crate::Layer::Air,
            surface_id: 0,
        };
        let kinematics = VectorKinematics {
            velocity: Vector3 { x: -5, y: 7, z: 9 },
            facing: Vector3 { x: 1, y: 2, z: 3 },
            homing_active: true,
        };
        let state = VectorState::from_pose(pose, kinematics);
        assert_eq!(
            state.position,
            Vector3 {
                x: i64::MIN,
                y: i64::MAX,
                z: -1
            }
        );
        assert_eq!(state.kinematics(), kinematics);
    }

    fn params() -> VectorParams {
        VectorParams {
            speed: ONE,
            min_speed: 0,
            acceleration: 0,
            drag: 0,
            gravity: 0,
            max_fall_speed: i64::MAX,
            turn_rate: 0,
            homing: false,
            preferred_height: 0,
            lift_rate: 0,
            homing_delay: 0,
            homing_altitude: 0,
            homing_altitude_enabled: false,
            ballistic_aim: false,
            flight_time: 0,
            initial_aim: InitialAim::Full,
        }
    }

    fn v(x: i64, y: i64, z: i64) -> Vector3 {
        Vector3 {
            x: x * ONE,
            y: y * ONE,
            z: z * ONE,
        }
    }

    #[test]
    fn extreme_coordinates_normalize_and_step_without_overflow() {
        let from = Vector3 {
            x: i64::MIN,
            y: i64::MIN,
            z: i64::MIN,
        };
        let to = Vector3 {
            x: i64::MAX,
            y: i64::MAX,
            z: i64::MAX,
        };
        let d = direction(from, to);
        assert!(d.x > 0 && d.y > 0 && d.z > 0);
        let result = step(
            launch(from, to, params(), Vector3::default()),
            params(),
            Some(to),
            1,
        );
        assert!(!result.reached);
        assert!(result.state.position.x > from.x);
    }

    #[test]
    fn point_collision_uses_the_actual_segment_at_extreme_widths() {
        assert!(!segment_reaches(v(0, 0, 0), v(2, 1, 0), v(1, 1, 0), 4));
        let low = Vector3 {
            x: i64::MIN,
            y: i64::MIN,
            z: i64::MIN,
        };
        let high = Vector3 {
            x: i64::MAX,
            y: i64::MAX,
            z: i64::MAX,
        };
        assert!(segment_reaches(low, high, Vector3::default(), 4));
        assert!(!segment_reaches(
            low,
            high,
            Vector3 {
                x: 0,
                y: i64::MAX,
                z: 0
            },
            4
        ));
    }

    #[test]
    fn ballistic_aim_uses_discrete_gravity_and_reaches_endpoint() {
        let mut p = params();
        p.ballistic_aim = true;
        p.flight_time = 4;
        p.gravity = ONE;
        let target = v(4, 0, 0);
        let mut state = launch(v(0, 0, 0), target, p, Vector3::default());
        for frame in 1..=4 {
            let result = step(state, p, Some(target), frame);
            state = result.state;
            if frame == 2 {
                assert_eq!(state.position.z, 2 * ONE);
            }
            assert_eq!(result.reached, frame == 4);
        }
        assert_eq!(state.position, target);
    }

    #[test]
    fn ballistic_aim_takes_precedence_over_initial_aim_axes() {
        let mut p = params();
        p.ballistic_aim = true;
        p.flight_time = 4;
        p.gravity = ONE;
        let target = v(4, 2, -3);
        let offset = v(0, 0, 1);
        let mut results = [VectorState::default(); 3];
        for (index, aim) in [InitialAim::None, InitialAim::Full, InitialAim::Horizontal]
            .into_iter()
            .enumerate()
        {
            p.initial_aim = aim;
            results[index] = launch(v(0, 0, 0), target, p, offset);
        }
        assert_eq!(results[0], results[1]);
        assert_eq!(results[1], results[2]);
    }

    #[test]
    fn authored_ballistic_velocity_is_not_erased_at_flight_time() {
        let mut p = params();
        p.ballistic_aim = true;
        p.flight_time = 4;
        p.gravity = ONE;
        let target = v(4, 0, 0);
        let mut state = launch(v(0, 0, 0), target, p, v(0, 0, 1));
        for frame in 1..=4 {
            let result = step(state, p, Some(target), frame);
            assert!(!result.reached);
            state = result.state;
        }
        assert_eq!(state.position, v(4, 0, 4));
    }

    #[test]
    fn delayed_homing_latches_through_descent() {
        let mut p = params();
        p.homing = true;
        p.initial_aim = InitialAim::None;
        p.homing_altitude = 2 * ONE;
        p.homing_altitude_enabled = true;
        let target = v(4, 0, 0);
        let mut state = launch(v(0, 0, 0), target, p, v(0, 0, 1));
        for frame in 1..=2 {
            state = step(state, p, Some(target), frame).state;
        }
        assert_eq!(state.position, v(0, 0, 2));
        state = step(state, p, Some(target), 3).state;
        assert!(state.homing_active);
        assert!(state.position.z < 2 * ONE);
        state = step(state, p, Some(target), 4).state;
        assert!(state.homing_active);
        assert!(state.position.x > 0);
    }

    #[test]
    fn delayed_homing_turns_from_the_authored_velocity() {
        let mut p = params();
        p.homing = true;
        p.initial_aim = InitialAim::None;
        p.homing_delay = 2;
        p.turn_rate = ONE / 100;
        let target = v(10, 0, 0);
        let mut state = launch(v(0, 0, 0), target, p, v(-1, 0, 0));
        assert_eq!(state.facing, v(-1, 0, 0));
        for frame in 1..=2 {
            state = step(state, p, Some(target), frame).state;
            assert_eq!(state.facing, v(-1, 0, 0));
        }
        let previous = state.facing;
        state = step(state, p, Some(target), 3).state;
        assert!(state.homing_active);
        assert!(
            state.velocity.x < 0,
            "the projectile must turn before moving east"
        );
        assert!(state.position.x < -2 * ONE);
        assert!(
            length([
                i128::from(state.facing.x) - i128::from(previous.x),
                i128::from(state.facing.y) - i128::from(previous.y),
                i128::from(state.facing.z) - i128::from(previous.z),
            ]) <= i128::from(p.turn_rate) + 4
        );
    }

    #[test]
    fn gravity_affects_position_while_homing_is_active() {
        let mut p = params();
        p.homing = true;
        p.gravity = ONE / 4;
        let target = v(10, 0, 0);
        let state = launch(v(0, 0, 0), target, p, Vector3::default());
        let first = step(state, p, Some(target), 1).state;
        assert!(first.homing_active);
        assert_eq!(first.position.z, -ONE / 4);
        assert_eq!(first.velocity.z, -ONE / 4);
        let second = step(first, p, Some(target), 2).state;
        assert!(second.position.z < first.position.z);
    }

    #[test]
    fn opposite_heading_uses_a_stable_turn_plane_without_stalling() {
        let mut p = params();
        p.homing = true;
        p.turn_rate = ONE / 64;
        p.min_speed = ONE;
        let target = v(-1000, 0, 0);
        let mut state = VectorState {
            position: v(0, 0, 0),
            velocity: v(1, 0, 0),
            facing: v(1, 0, 0),
            homing_active: false,
        };
        for frame in 1..=200 {
            let previous = state.facing;
            state = step(state, p, Some(target), frame).state;
            assert!(magnitude(state.velocity) >= ONE - 4);
            let change = length([
                i128::from(state.facing.x) - i128::from(previous.x),
                i128::from(state.facing.y) - i128::from(previous.y),
                i128::from(state.facing.z) - i128::from(previous.z),
            ]);
            assert!(change <= i128::from(p.turn_rate) + 4);
        }
        assert!(state.facing.x < 0);
        assert!(state.position.y > 0);
    }

    #[test]
    fn drag_gravity_and_fall_limit_compose() {
        let mut p = params();
        p.drag = ONE / 2;
        p.gravity = ONE;
        p.max_fall_speed = ONE / 4;
        let state = VectorState {
            position: v(0, 0, 2),
            velocity: v(1, 0, 0),
            ..VectorState::default()
        };
        let first = step(state, p, None, 1).state;
        assert_eq!(first.position.x, ONE / 2);
        assert_eq!(first.position.z, 2 * ONE - ONE / 4);
        assert_eq!(first.velocity.z, -ONE / 4);
        let second = step(first, p, None, 2).state;
        assert_eq!(second.position.z, 2 * ONE - ONE / 2);
        assert_eq!(second.velocity.z, -ONE / 4);
    }
}
