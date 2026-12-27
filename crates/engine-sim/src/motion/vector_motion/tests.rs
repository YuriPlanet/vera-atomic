// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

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
        planar: false,
        ascent: None,
        blend_span: 0,
        speed_per_tick: ONE,
        min_speed_per_tick: 0,
        thrust: 0,
        drag: 0,
        gravity: 0,
        max_fall_speed: i64::MAX,
        steering_gain: 0,
        rotation: None,
        homing: false,
        preferred_height: 0,
        lift_rate: 0,
        homing_delay: 0,
        homing_altitude: 0,
        homing_altitude_enabled: false,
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
    p.initial_aim = InitialAim::Ballistic;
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
fn authored_ballistic_velocity_is_not_erased_at_flight_time() {
    let mut p = params();
    p.initial_aim = InitialAim::Ballistic;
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
    p.steering_gain = ONE / 100;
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
        ]) <= i128::from(p.steering_gain) + 4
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
    p.steering_gain = ONE / 64;
    p.min_speed_per_tick = ONE;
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
        assert!(change <= i128::from(p.steering_gain) + 4);
    }
    assert!(state.facing.x < 0);
    assert!(state.position.y > 0);
}

#[test]
fn thrust_accelerates_from_rest_along_the_initial_facing() {
    let mut p = params();
    p.initial_aim = InitialAim::None;
    p.thrust = ONE / 4;
    let state = launch(v(0, 0, 0), v(4, 0, 0), p, Vector3::default());
    assert_eq!(state.velocity, Vector3::default());
    assert_eq!(state.facing, v(1, 0, 0));
    let first = step(state, p, None, 1);
    assert_eq!(
        first.state.velocity,
        Vector3 {
            x: ONE / 4,
            y: 0,
            z: 0,
        }
    );
    assert_eq!(first.state.position.x, ONE / 4);
    let second = step(first.state, p, None, 2);
    assert_eq!(second.state.velocity.x, ONE / 2);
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

#[test]
fn relative_sweep_and_angular_limits_cover_crossing_and_tangent_cases() {
    let mut p = params();
    p.rotation = Some(8192);
    let east = v(1, 0, 0);
    let north = v(0, -1, 0);
    let turn = steer(east, north, &p);
    assert_eq!(vector_facing(turn, 0), 57344);
    assert!(passes_within(
        v(0, 0, 2),
        v(2, 0, 2),
        v(1, -1, 2),
        v(1, 1, 2),
        ONE / 4
    ));
    assert!(!passes_within(
        v(0, 0, 2),
        v(2, 0, 2),
        v(1, -1, 3),
        v(1, 1, 3),
        ONE / 4
    ));
    assert!(passes_within(
        v(0, 0, 2),
        v(2, 0, 2),
        v(1, -1, 3),
        v(1, 1, 3),
        ONE
    ));
    assert!(!passes_within(
        v(0, 0, 0),
        v(1, 0, 0),
        v(3, 0, 0),
        v(4, 0, 0),
        ONE
    ));
}

#[test]
fn climb_turns_continuously_and_converges_from_every_launch_quadrant() {
    for (speed, accel, angle) in [(46, 8, 834), (38, 4, 522)] {
        let p = VectorParams {
            speed_per_tick: speed * ONE / 256,
            thrust: accel * ONE / 2560,
            rotation: Some(angle),
            ascent: Some(engine_schema::Ascent {
                height: 3 * ONE,
                rest: 0,
                pitch: ONE / 2,
                wait: 0,
                descent: engine_schema::Descent::Dive(ONE),
                probe: 0,
                raise_rate: 0,
            }),
            ..params()
        };
        for radius in [5, 6, 7, 8, 12, 18, 25] {
            for sector in 0..32 {
                let mut position = v(0, 0, 0);
                position.z = ONE * 102 / 256;
                let mut state = VectorState {
                    position,
                    velocity: Vector3::default(),
                    facing: v(1, 0, 0),
                    homing_active: false,
                };
                let target = scale(facing_vector(sector * 2048), radius * ONE);
                let mut arrived = false;
                for frame in 1..900 {
                    let last = state;
                    let proposal = step(state, p, Some(target), frame);
                    state = proposal.state;
                    if last.velocity != Vector3::default() {
                        let dot = i128::from(last.facing.x) * i128::from(state.facing.x)
                            + i128::from(last.facing.y) * i128::from(state.facing.y)
                            + i128::from(last.facing.z) * i128::from(state.facing.z);
                        assert!(
                            dot >= i128::from(ONE) * i128::from(facing_vector(angle + 2).x),
                            "turn spike at {frame} sector {sector}"
                        );
                    }
                    if last.homing_active {
                        let flat =
                            |a: Vector3| direction(Vector3::default(), Vector3 { z: 0, ..a });
                        let u = flat(last.facing);
                        let w = flat(state.facing);
                        let yaw =
                            i128::from(u.x) * i128::from(w.x) + i128::from(u.y) * i128::from(w.y);
                        assert!(
                            yaw >= i128::from(ONE) * i128::from(facing_vector(angle + 2).x),
                            "yaw spike at {frame} sector {sector}"
                        );
                    }
                    if proposal.reached {
                        arrived = true;
                        break;
                    }
                }
                assert!(
                    arrived,
                    "speed {speed} range {radius} sector {sector} {state:?}"
                );
            }
        }
    }
}

#[test]
fn blended_pitch_uses_captured_distance_and_clamps_turning_away() {
    let start = ONE / 2;
    let drop = i128::from(4 * ONE);
    assert_eq!(blended_pitch(start, 8 * ONE, 11 * ONE, drop), start);
    assert_eq!(blended_pitch(start, 8 * ONE, 8 * ONE, drop), start);
    assert_eq!(blended_pitch(start, 8 * ONE, 4 * ONE, drop), 0);
    assert_eq!(blended_pitch(start, 8 * ONE, 0, drop), -ONE);
    assert_eq!(blended_pitch(start, 0, 0, drop), -ONE);
}
