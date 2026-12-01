// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Integer-only trajectory primitives. Direction is normalized in the max norm.
use super::{Position, SimFixed};
const ONE: i128 = 1_i128 << 32;

pub(super) fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

pub(super) fn scatter(seed: u64, radius: i64) -> i64 {
    let width = (radius as u64) * 2 + 1;
    (mix(seed) % width) as i64 - radius
}

pub(super) fn offset(value: i64, offset: i64) -> i64 {
    (i128::from(value) + i128::from(offset)).clamp(i128::from(i64::MIN), i128::from(i64::MAX))
        as i64
}

pub(super) fn direction(from: Position, to: Position) -> (i64, i64) {
    let dx = i128::from(to.x.to_bits()) - i128::from(from.x.to_bits());
    let dy = i128::from(to.y.to_bits()) - i128::from(from.y.to_bits());
    let distance = dx.abs().max(dy.abs());
    if distance == 0 {
        (0, 0)
    } else {
        ((dx * ONE / distance) as i64, (dy * ONE / distance) as i64)
    }
}

pub(super) fn linear(from: Position, to: Position, speed: i64) -> (Position, bool) {
    let dx = i128::from(to.x.to_bits()) - i128::from(from.x.to_bits());
    let dy = i128::from(to.y.to_bits()) - i128::from(from.y.to_bits());
    let distance = dx.abs().max(dy.abs());
    if distance <= i128::from(speed) {
        return (to, true);
    }
    let axis = |value: i64, delta: i128| {
        SimFixed::from_bits((i128::from(value) + delta * i128::from(speed) / distance) as i64)
    };
    (
        Position {
            x: axis(from.x.to_bits(), dx),
            y: axis(from.y.to_bits(), dy),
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
    if arrived {
        return aim_z;
    }
    let distance = |a: Position, b: Position| {
        (i128::from(a.x.to_bits()) - i128::from(b.x.to_bits()))
            .abs()
            .max((i128::from(a.y.to_bits()) - i128::from(b.y.to_bits())).abs())
    };
    let remaining = distance(from, aim);
    if remaining == 0 {
        return aim_z;
    }
    let step = distance(from, next).min(remaining);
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
    let desired = direction(from, aim);
    let approach = |old: i64, new: i64| old + (new - old).clamp(-turn, turn);
    let heading = (
        approach(previous.0, desired.0),
        approach(previous.1, desired.1),
    );
    let dx = i128::from(aim.x.to_bits()) - i128::from(from.x.to_bits());
    let dy = i128::from(aim.y.to_bits()) - i128::from(from.y.to_bits());
    let distance = dx.abs().max(dy.abs());
    if distance == 0
        || (distance <= i128::from(speed)
            && (desired.0 - previous.0).abs() <= turn
            && (desired.1 - previous.1).abs() <= turn)
    {
        return (aim, desired, true);
    }
    let axis = |value: i64, heading: i64| {
        let delta = i128::from(speed) * i128::from(heading) / ONE;
        SimFixed::from_bits(
            (i128::from(value) + delta).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64,
        )
    };
    (
        Position {
            x: axis(from.x.to_bits(), heading.0),
            y: axis(from.y.to_bits(), heading.1),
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
