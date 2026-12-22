// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Fixed-wing inbound course guidance.
use super::*;

fn radius(speed: i64, turn: i64) -> i128 {
    (i128::from(speed) * i128::from(ONE))
        .checked_div(i128::from(turn))
        .unwrap_or_default()
}

pub(super) fn boundary_margin(speed: i64, turn: i64) -> i128 {
    radius(speed, turn) + i128::from(ONE)
}

// Follow an inbound line through the requested cell rather than orbiting an
// unreachable point inside a fixed-wing unit's minimum turning circle.
pub(super) fn course_target(
    policy: &engine_schema::FlightPolicy,
    origin: CellCoord,
    destination: Vector3,
    current: VectorState,
    params: &mut VectorParams,
    retry: &mut bool,
    bounds: engine_map::CellBounds,
) -> Vector3 {
    let start = Position::at_cell_center(origin);
    let from = Vector3 {
        x: start.x.to_bits(),
        y: start.y.to_bits(),
        z: destination.z,
    };
    let mut axis = vector_motion::direction(
        from,
        Vector3 {
            z: from.z,
            ..destination
        },
    );
    if axis.x == 0 && axis.y == 0 {
        axis = Vector3 {
            x: current.facing.x,
            y: current.facing.y,
            z: 0,
        };
        if axis.x == 0 && axis.y == 0 {
            axis.x = ONE;
        }
    }
    let dx = i128::from(current.position.x) - i128::from(from.x);
    let dy = i128::from(current.position.y) - i128::from(from.y);
    let along = (dx * i128::from(axis.x) + dy * i128::from(axis.y)) / i128::from(ONE);
    let lateral = (dx * i128::from(axis.y) - dy * i128::from(axis.x)) / i128::from(ONE);
    let alignment = i128::from(current.facing.x) * i128::from(axis.x)
        + i128::from(current.facing.y) * i128::from(axis.y);
    let radius = radius(params.min_speed_per_tick, params.steering_gain)
        .clamp(i128::from(ONE), i128::from(16 * ONE));
    let goal_along = ((i128::from(destination.x) - i128::from(from.x)) * i128::from(axis.x)
        + (i128::from(destination.y) - i128::from(from.y)) * i128::from(axis.y))
        / i128::from(ONE);
    if along > goal_along + i128::from(ONE) {
        *retry = true;
    }
    let off_course = lateral.abs() > i128::from(policy.approach_tolerance)
        || alignment < i128::from(ONE) * i128::from(policy.approach_alignment);
    if off_course && params.min_speed_per_tick > 0 {
        params.speed_per_tick = params.min_speed_per_tick;
    }
    let clamp = |v: i128| v.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
    if *retry {
        // Re-enter a fixed staging area behind the target before another pass.
        // Its clamp is guidance only: no physical position is teleported.
        let low_x = i128::from(bounds.min().x) * i128::from(ONE);
        let low_y = i128::from(bounds.min().y) * i128::from(ONE);
        let high_x = low_x + bounds.width() as i128 * i128::from(ONE);
        let high_y = low_y + bounds.height() as i128 * i128::from(ONE);
        let margin_x = (radius + i128::from(ONE)).min((high_x - low_x) / 2);
        let margin_y = (radius + i128::from(ONE)).min((high_y - low_y) / 2);
        let staging_distance = radius * i128::from(policy.reentry_distance) / i128::from(ONE);
        let stage = Vector3 {
            x: clamp(
                (i128::from(destination.x)
                    - staging_distance * i128::from(axis.x) / i128::from(ONE))
                .clamp(low_x + margin_x, high_x - margin_x),
            ),
            y: clamp(
                (i128::from(destination.y)
                    - staging_distance * i128::from(axis.y) / i128::from(ONE))
                .clamp(low_y + margin_y, high_y - margin_y),
            ),
            z: destination.z,
        };
        let distance = (i128::from(current.position.x) - i128::from(stage.x))
            .abs()
            .max((i128::from(current.position.y) - i128::from(stage.y)).abs());
        if distance <= radius * 2
            && alignment > i128::from(ONE) * i128::from(policy.reentry_alignment)
        {
            *retry = false;
        } else {
            if params.min_speed_per_tick > 0 {
                params.speed_per_tick = params.min_speed_per_tick;
            }
            return stage;
        }
    }
    let desired = along.saturating_add(radius * 2);
    Vector3 {
        x: clamp(
            i128::from(from.x)
                + (desired * i128::from(axis.x) - lateral * i128::from(axis.y) * 2)
                    / i128::from(ONE),
        ),
        y: clamp(
            i128::from(from.y)
                + (desired * i128::from(axis.y) + lateral * i128::from(axis.x) * 2)
                    / i128::from(ONE),
        ),
        z: destination.z,
    }
}

pub(super) fn alignment(heading: Vector3, desired: Vector3) -> i64 {
    ((i128::from(heading.x) * i128::from(desired.x)
        + i128::from(heading.y) * i128::from(desired.y))
        >> 32) as i64
}

pub(super) fn approach(
    policy: &engine_schema::FlightPolicy,
    state: VectorState,
    target: Vector3,
    params: &mut VectorParams,
) {
    let desired = vector_motion::direction(
        state.position,
        Vector3 {
            z: state.position.z,
            ..target
        },
    );
    let distance = state
        .position
        .x
        .abs_diff(target.x)
        .max(state.position.y.abs_diff(target.y));
    if params.steering_gain > 0 && alignment(state.facing, desired) < policy.approach_alignment {
        // Limit curvature by the remaining distance. Even a transversal
        // approach now rotates faster than the line of sight.
        let limit = (i128::from(distance) * i128::from(params.steering_gain)) >> 33;
        params.speed_per_tick = i128::from(params.speed_per_tick).min(limit.max(1)) as i64;
        params.min_speed_per_tick = params.min_speed_per_tick.min(params.speed_per_tick);
    }
}
