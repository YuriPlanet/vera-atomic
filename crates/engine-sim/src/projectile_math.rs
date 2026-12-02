// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Integer-only trajectory primitives using Euclidean horizontal distances.
use super::{Position, SimFixed};
const ONE: i128 = 1_i128 << 32;

// Round up so normalization and step limits never underestimate distance. The
// two largest possible i64 coordinate differences can overflow their sum of
// squares; halving with upward rounding handles that case conservatively.
fn distance(dx: i128, dy: i128) -> i128 {
    let x = dx.unsigned_abs();
    let y = dy.unsigned_abs();
    let (sum, scale) = match (x * x).checked_add(y * y) {
        Some(sum) => (sum, 1),
        None => {
            let x = x.div_ceil(2);
            let y = y.div_ceil(2);
            (x * x + y * y, 2)
        }
    };
    let root = sum.isqrt();
    ((root + u128::from(root * root != sum)) * scale) as i128
}

fn displacement(speed: i64, heading: (i64, i64)) -> (i128, i128) {
    let mut dx = i128::from(speed) * i128::from(heading.0) / ONE;
    let mut dy = i128::from(speed) * i128::from(heading.1) / ONE;
    if dx * dx + dy * dy > i128::from(speed) * i128::from(speed) {
        let length = distance(dx, dy);
        dx = dx * i128::from(speed) / length;
        dy = dy * i128::from(speed) / length;
    }
    if dx == 0 && dy == 0 && heading != (0, 0) {
        if heading.0.abs() >= heading.1.abs() {
            dx = i128::from(heading.0.signum());
        } else {
            dy = i128::from(heading.1.signum());
        }
    }
    (dx, dy)
}

pub(super) fn scatter(seed: u64, radius: i64) -> i64 {
    let width = (radius as u64) * 2 + 1;
    (engine_math::mix_u64(seed) % width) as i64 - radius
}

pub(super) fn offset(value: i64, offset: i64) -> i64 {
    (i128::from(value) + i128::from(offset)).clamp(i128::from(i64::MIN), i128::from(i64::MAX))
        as i64
}

pub(super) fn direction(from: Position, to: Position) -> (i64, i64) {
    let dx = i128::from(to.x.to_bits()) - i128::from(from.x.to_bits());
    let dy = i128::from(to.y.to_bits()) - i128::from(from.y.to_bits());
    direction_for_delta(dx, dy, distance(dx, dy))
}

fn direction_for_delta(dx: i128, dy: i128, distance: i128) -> (i64, i64) {
    if distance == 0 {
        (0, 0)
    } else {
        ((dx * ONE / distance) as i64, (dy * ONE / distance) as i64)
    }
}

pub(super) fn linear(from: Position, to: Position, speed: i64) -> (Position, bool) {
    step_toward(from, to, speed, distance)
}

pub(super) fn vertical_approach(from: Position, to: Position, speed: i64) -> (Position, bool) {
    step_toward(from, to, speed, |dx, dy| dx.abs().max(dy.abs()))
}

fn step_toward(
    from: Position,
    to: Position,
    speed: i64,
    measure: impl FnOnce(i128, i128) -> i128,
) -> (Position, bool) {
    let dx = i128::from(to.x.to_bits()) - i128::from(from.x.to_bits());
    let dy = i128::from(to.y.to_bits()) - i128::from(from.y.to_bits());
    let distance = measure(dx, dy);
    if distance <= i128::from(speed) {
        return (to, true);
    }
    let (mut sx, mut sy) = (
        dx * i128::from(speed) / distance,
        dy * i128::from(speed) / distance,
    );
    if sx == 0 && sy == 0 {
        if dx.abs() >= dy.abs() {
            sx = dx.signum();
        } else {
            sy = dy.signum();
        }
    }
    let axis = |value: i64, delta: i128| SimFixed::from_bits((i128::from(value) + delta) as i64);
    (
        Position {
            x: axis(from.x.to_bits(), sx),
            y: axis(from.y.to_bits(), sy),
        },
        false,
    )
}

pub(super) fn arc(
    origin: Position,
    aim: Position,
    origin_z: SimFixed,
    aim_z: SimFixed,
    height: i64,
    elapsed: u32,
    time: u32,
) -> (Position, SimFixed) {
    let elapsed = i128::from(elapsed.min(time));
    let time = i128::from(time);
    let axis = |a: i64, b: i64| {
        SimFixed::from_bits(
            (i128::from(a) + (i128::from(b) - i128::from(a)) * elapsed / time) as i64,
        )
    };
    let baseline = i128::from(origin_z.to_bits())
        + (i128::from(aim_z.to_bits()) - i128::from(origin_z.to_bits())) * elapsed / time;
    let z = baseline + 4 * i128::from(height) * elapsed * (time - elapsed) / (time * time);
    (
        Position {
            x: axis(origin.x.to_bits(), aim.x.to_bits()),
            y: axis(origin.y.to_bits(), aim.y.to_bits()),
        },
        SimFixed::from_bits(z.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64),
    )
}

pub(super) fn advance_z(
    from: Position,
    next: Position,
    aim: Position,
    current_z: SimFixed,
    aim_z: SimFixed,
    arrived: bool,
) -> SimFixed {
    if arrived || current_z == aim_z {
        return aim_z;
    }
    let between = |a: Position, b: Position| {
        distance(
            i128::from(a.x.to_bits()) - i128::from(b.x.to_bits()),
            i128::from(a.y.to_bits()) - i128::from(b.y.to_bits()),
        )
    };
    let remaining = between(from, aim);
    if remaining == 0 {
        return aim_z;
    }
    let step = between(from, next).min(remaining);
    let z = i128::from(current_z.to_bits())
        + (i128::from(aim_z.to_bits()) - i128::from(current_z.to_bits())) * step / remaining;
    SimFixed::from_bits(z.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
}

pub(super) fn guided(
    from: Position,
    aim: Position,
    speed: i64,
    turn: i64,
    previous: (i64, i64),
) -> (Position, (i64, i64), bool) {
    let dx = i128::from(aim.x.to_bits()) - i128::from(from.x.to_bits());
    let dy = i128::from(aim.y.to_bits()) - i128::from(from.y.to_bits());
    let distance = distance(dx, dy);
    let desired = direction_for_delta(dx, dy, distance);
    let delta = (desired.0 - previous.0, desired.1 - previous.1);
    let largest = delta.0.abs().max(delta.1.abs());
    let heading = if largest <= turn {
        desired
    } else {
        let approach = |old: i64, change: i64| {
            old + (i128::from(change) * i128::from(turn) / i128::from(largest)) as i64
        };
        (approach(previous.0, delta.0), approach(previous.1, delta.1))
    };
    if distance == 0 {
        return (aim, heading, true);
    }
    if distance <= i128::from(speed) {
        let hx = i128::from(heading.0);
        let hy = i128::from(heading.1);
        // An exact forward landing can differ from the normalized heading by
        // the last step's fixed-point rounding. Keep the rate-limited heading.
        let forward = dx * hx + dy * hy > 0;
        let aligned = (dx * hy - dy * hx).abs() <= hx.abs().max(hy.abs()) * 2;
        if largest <= turn || (forward && aligned) {
            return (aim, heading, true);
        }
    }
    let (step_x, step_y) = displacement(speed, heading);
    let axis = |value: i64, delta: i128| {
        SimFixed::from_bits(
            (i128::from(value) + delta).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64,
        )
    };
    (
        Position {
            x: axis(from.x.to_bits(), step_x),
            y: axis(from.y.to_bits(), step_y),
        },
        heading,
        false,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pos(x: i32, y: i32) -> Position {
        Position {
            x: SimFixed::from_int(x),
            y: SimFixed::from_int(y),
        }
    }
    #[test]
    fn arc_is_symmetric_and_exact_at_endpoints() {
        let h = 2_i64 << 32;
        let z = SimFixed::from_bits(0);
        assert_eq!(arc(pos(0, 0), pos(4, 0), z, z, h, 0, 4).1, z);
        assert_eq!(
            arc(pos(0, 0), pos(4, 0), z, z, h, 2, 4),
            (pos(2, 0), SimFixed::from_bits(h))
        );
        assert_eq!(
            arc(pos(0, 0), pos(4, 0), z, z, h, 1, 4).1,
            arc(pos(0, 0), pos(4, 0), z, z, h, 3, 4).1
        );
        assert_eq!(arc(pos(0, 0), pos(4, 0), z, z, h, 4, 4), (pos(4, 0), z));
    }
    #[test]
    fn heading_changes_are_bounded() {
        let one = 1_i64 << 32;
        let (_, heading, reached) = guided(pos(0, 0), pos(0, 5), one, one / 4, (one, 0));
        assert_eq!(heading, (one * 3 / 4, one / 4));
        assert!(!reached);
        let (_, _, reached) = guided(pos(0, 0), pos(-1, 0), one, 1, (one, 0));
        assert!(
            !reached,
            "a nearby target behind the flight still needs a turn"
        );
        assert_eq!(vertical_approach(pos(0, 0), pos(2, 2), one).0, pos(1, 1));
    }
    #[test]
    fn euclidean_steps_and_turns_obey_speed_and_arrive() {
        let one = 1_i64 << 32;
        for target in [pos(8, 0), pos(8, 8), pos(-8, 8), pos(3, 4)] {
            let mut at = pos(0, 0);
            let mut heading = direction(at, target);
            for _ in 0..32 {
                let (next, next_heading, arrived) = guided(at, target, one, one / 4, heading);
                let dx = i128::from(next.x.to_bits()) - i128::from(at.x.to_bits());
                let dy = i128::from(next.y.to_bits()) - i128::from(at.y.to_bits());
                assert!(dx * dx + dy * dy <= i128::from(one) * i128::from(one));
                assert!((next_heading.0 - heading.0).abs() <= one / 4);
                assert!((next_heading.1 - heading.1).abs() <= one / 4);
                at = next;
                heading = next_heading;
                if arrived {
                    break;
                }
            }
            assert_eq!(at, target);
            let (step, arrived) = linear(pos(0, 0), target, one);
            let dx = i128::from(step.x.to_bits());
            let dy = i128::from(step.y.to_bits());
            assert!(dx * dx + dy * dy <= i128::from(one) * i128::from(one));
            assert!(!arrived);
        }
    }
    #[test]
    fn tiny_and_extreme_distances_do_not_overflow_or_stall() {
        let raw = |x, y| Position {
            x: SimFixed::from_bits(x),
            y: SimFixed::from_bits(y),
        };
        let mut at = raw(0, 0);
        let target = raw(1, 1);
        for _ in 0..2 {
            at = linear(at, target, 1).0;
        }
        assert_eq!(at, target);
        at = raw(0, 0);
        let mut heading = direction(at, target);
        for _ in 0..3 {
            let result = guided(at, target, 1, 1_i64 << 32, heading);
            at = result.0;
            heading = result.1;
            if result.2 {
                break;
            }
        }
        assert_eq!(at, target);
        let from = raw(i64::MIN, i64::MIN);
        let to = raw(i64::MAX, i64::MAX);
        let heading = direction(from, to);
        assert!(heading.0 > 0 && heading.1 > 0);
        let (next, reached) = linear(from, to, 1_i64 << 32);
        assert!(!reached);
        assert!(next.x.to_bits() > i64::MIN && next.y.to_bits() > i64::MIN);
        let (next, _, reached) = guided(from, to, 1_i64 << 32, 1_i64 << 32, heading);
        assert!(!reached);
        assert!(next.x.to_bits() > i64::MIN && next.y.to_bits() > i64::MIN);
    }
    #[test]
    fn height_uses_euclidean_step_fraction() {
        assert_eq!(
            advance_z(
                pos(0, 0),
                pos(3, 4),
                pos(6, 8),
                SimFixed::from_int(0),
                SimFixed::from_int(10),
                false
            ),
            SimFixed::from_int(5)
        );
    }
    #[test]
    fn absolute_heights_interpolate_snap_and_saturate() {
        let from = pos(0, 0);
        let to = pos(4, 0);
        let low = SimFixed::from_int(-2);
        let high = SimFixed::from_int(2);
        assert_eq!(
            advance_z(from, pos(1, 0), to, low, high, false),
            SimFixed::from_int(-1)
        );
        assert_eq!(advance_z(from, from, from, low, high, true), high);
        assert_eq!(
            arc(from, to, low, high, 2 << 32, 2, 4).1,
            SimFixed::from_int(2)
        );
        let max = SimFixed::from_bits(i64::MAX);
        assert_eq!(arc(from, to, max, max, 2 << 32, 2, 4).1, max);
    }
    #[test]
    fn scatter_is_deterministic_and_bounded() {
        for seed in 0..1000 {
            let value = scatter(seed, 12345);
            assert!((-12345..=12345).contains(&value));
            assert_eq!(value, scatter(seed, 12345));
        }
    }
}
