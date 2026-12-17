// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Fixed-point quadratic corner geometry. The caller owns admission and commit.
use super::{CellCoord, Position, SimFixed, straight};

const ONE: u64 = 1_u64 << 32;
const SEGMENTS: u64 = 16;
const SEGMENT_T: u64 = ONE / SEGMENTS;
const INV_SQRT2_Q32: i128 = 3_037_000_499;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CornerArc {
    pub start: Position,
    pub control: Position,
    pub end: Position,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ArcProgress {
    pub curve: CornerArc,
    pub t: u64,
    pub cell: CellCoord,
    pub credit: i64,
    pub cut: Option<u64>,
}

/// Construct a turn wholly within its control cell. A few fixed-point units
/// of inset make both boundary endpoints unambiguously belong to that cell.
pub(super) fn candidate(
    from: CellCoord,
    turn: CellCoord,
    next: CellCoord,
    current: Position,
    radius: i64,
) -> Option<ArcProgress> {
    let incoming = (
        i64::from(turn.x) - i64::from(from.x),
        i64::from(turn.y) - i64::from(from.y),
    );
    let outgoing = (
        i64::from(next.x) - i64::from(turn.x),
        i64::from(next.y) - i64::from(turn.y),
    );
    if incoming == (0, 0)
        || outgoing == (0, 0)
        || incoming.0.abs().max(incoming.1.abs()) != 1
        || outgoing.0.abs().max(outgoing.1.abs()) != 1
        || incoming.0 * outgoing.1 == incoming.1 * outgoing.0
        || incoming.0 * outgoing.0 + incoming.1 * outgoing.1 < 0
    {
        return None;
    }
    let a = straight::center(from);
    let b = straight::center(turn);
    let dx = i128::from(current.x.to_bits()) - i128::from(a.x.to_bits());
    let dy = i128::from(current.y.to_bits()) - i128::from(a.y.to_bits());
    if (dx * i128::from(incoming.1) - dy * i128::from(incoming.0)).abs() > 4 {
        return None;
    }
    let max_offset = (1_i64 << 31) - 8;
    let offset = |direction: (i64, i64)| {
        let distance = if direction.0 != 0 && direction.1 != 0 {
            ((i128::from(radius) * INV_SQRT2_Q32) >> 32) as i64
        } else {
            radius
        };
        distance.min(max_offset)
    };
    let incoming_offset = offset(incoming);
    let outgoing_offset = offset(outgoing);
    // A one-unit radius rounds a diagonal tangent to zero. Fall back to a
    // normal cell turn instead of installing a degenerate curve.
    if incoming_offset <= 0 || outgoing_offset <= 0 {
        return None;
    }
    let point = |direction: (i64, i64), sign: i64, distance: i64| Position {
        x: SimFixed::from_bits(b.x.to_bits() + sign * direction.0 * distance),
        y: SimFixed::from_bits(b.y.to_bits() + sign * direction.1 * distance),
    };
    let start = point(incoming, -1, incoming_offset);
    let end = point(outgoing, 1, outgoing_offset);
    let remaining = (i128::from(start.x.to_bits()) - i128::from(current.x.to_bits()))
        * i128::from(incoming.0)
        + (i128::from(start.y.to_bits()) - i128::from(current.y.to_bits()))
            * i128::from(incoming.1);
    if remaining < 0 || start.cell_floor() != turn || end.cell_floor() != turn {
        return None;
    }
    Some(ArcProgress {
        curve: CornerArc {
            start,
            control: b,
            end,
        },
        t: 0,
        cell: turn,
        credit: 0,
        cut: None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Advance {
    pub t: u64,
    pub position: Position,
    pub facing: u16,
    pub remaining: i64,
}

fn lerp(a: Position, b: Position, t: u64) -> Position {
    fn axis(a: i64, b: i64, t: u64) -> SimFixed {
        let value = i128::from(a) + (((i128::from(b) - i128::from(a)) * i128::from(t)) >> 32);
        SimFixed::from_bits(value as i64)
    }
    Position {
        x: axis(a.x.to_bits(), b.x.to_bits(), t),
        y: axis(a.y.to_bits(), b.y.to_bits(), t),
    }
}

fn distance(a: Position, b: Position) -> u64 {
    let dx = (i128::from(a.x.to_bits()) - i128::from(b.x.to_bits())).unsigned_abs();
    let dy = (i128::from(a.y.to_bits()) - i128::from(b.y.to_bits())).unsigned_abs();
    let squared = dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy));
    let root = squared.isqrt();
    (root + u128::from(root * root != squared)).min(u128::from(u64::MAX)) as u64
}

impl CornerArc {
    #[cfg(test)]
    pub(super) fn midpoint(a: Position, b: Position) -> Position {
        lerp(a, b, ONE / 2)
    }

    pub(super) fn position(self, t: u64) -> Position {
        let t = t.min(ONE);
        lerp(
            lerp(self.start, self.control, t),
            lerp(self.control, self.end, t),
            t,
        )
    }

    pub(super) fn facing(self, t: u64) -> u16 {
        let t = t.min(ONE);
        let tangent = |a: i64, b: i64, c: i64| {
            (i128::from(b) - i128::from(a)) * i128::from(ONE - t)
                + (i128::from(c) - i128::from(b)) * i128::from(t)
        };
        straight::facing_components(
            tangent(
                self.start.x.to_bits(),
                self.control.x.to_bits(),
                self.end.x.to_bits(),
            ),
            tangent(
                self.start.y.to_bits(),
                self.control.y.to_bits(),
                self.end.y.to_bits(),
            ),
        )
    }

    /// Conservative fixed-point bounds from the sub-curve's control polygon.
    pub(super) fn bounds(self, t0: u64, t1: u64) -> (Position, Position) {
        let t0 = t0.min(ONE);
        let t1 = t1.min(ONE).max(t0);
        let a = self.position(t0);
        let b = self.position(t1);
        let control = lerp(
            lerp(self.start, self.control, t0),
            lerp(self.control, self.end, t0),
            t1,
        );
        let axis = |a: i64, b: i64, c: i64| {
            (
                SimFixed::from_bits(a.min(b).min(c).saturating_sub(4)),
                SimFixed::from_bits(a.max(b).max(c).saturating_add(4)),
            )
        };
        let (min_x, max_x) = axis(a.x.to_bits(), b.x.to_bits(), control.x.to_bits());
        let (min_y, max_y) = axis(a.y.to_bits(), b.y.to_bits(), control.y.to_bits());
        (
            Position { x: min_x, y: min_y },
            Position { x: max_x, y: max_y },
        )
    }

    /// Spend distance along a deterministic 16-chord approximation. Report each
    /// chord endpoint so collision admission can inspect the entire swept path.
    /// The visitor must stage its work: a later chord can reject the whole step.
    pub(super) fn advance(
        self,
        mut t: u64,
        speed: i64,
        mut visit: impl FnMut(u64, u64, Position, Position) -> bool,
    ) -> Option<Advance> {
        t = t.min(ONE);
        let mut remaining = speed.max(0) as u64;
        let mut position = self.position(t);
        while t < ONE && remaining > 0 {
            let next_t = (((t / SEGMENT_T) + 1) * SEGMENT_T).min(ONE);
            let endpoint = self.position(next_t);
            let length = distance(position, endpoint);
            let proposed_t = if length <= remaining || length == 0 {
                next_t
            } else {
                // Parameter speed varies through a quadratic. Binary search
                // the chord instead of assuming parameter speed is constant.
                let (mut low, mut high) = (t, next_t);
                while low + 1 < high {
                    let middle = low + (high - low) / 2;
                    if distance(position, self.position(middle)) <= remaining {
                        low = middle;
                    } else {
                        high = middle;
                    }
                }
                low
            };
            if proposed_t == t {
                break;
            }
            let proposed = self.position(proposed_t);
            if !visit(t, proposed_t, position, proposed) {
                return None;
            }
            let spent = distance(position, proposed);
            remaining = remaining.saturating_sub(spent);
            position = proposed;
            t = proposed_t;
            if proposed_t != next_t {
                break;
            }
        }
        Some(Advance {
            t,
            position,
            facing: self.facing(t),
            remaining: remaining.min(i64::MAX as u64) as i64,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::CellCoord;

    fn center(x: i32, y: i32) -> Position {
        straight::center(CellCoord { x, y })
    }

    #[test]
    fn chained_s_curve_has_continuous_position_and_tangent() {
        let (a, b, c, d) = (center(0, 0), center(1, 0), center(1, 1), center(2, 1));
        let first = CornerArc {
            start: CornerArc::midpoint(a, b),
            control: b,
            end: CornerArc::midpoint(b, c),
        };
        let second = CornerArc {
            start: first.end,
            control: c,
            end: CornerArc::midpoint(c, d),
        };
        assert_eq!(first.position(ONE), second.position(0));
        assert_eq!(first.facing(ONE), second.facing(0));
    }

    #[test]
    fn progress_is_forward_and_carries_residual() {
        let arc = CornerArc {
            start: center(0, 0),
            control: center(1, 0),
            end: center(1, 1),
        };
        let mut t = 0;
        let mut visited = 0;
        loop {
            let step = arc
                .advance(t, (ONE / 8) as i64, |_, _, _, _| {
                    visited += 1;
                    true
                })
                .unwrap();
            assert!(step.t > t);
            t = step.t;
            if t == ONE {
                assert!(step.remaining > 0);
                break;
            }
        }
        assert!(visited >= SEGMENTS);
    }

    #[test]
    fn rejected_sweep_has_no_partial_result() {
        let arc = CornerArc {
            start: center(0, 0),
            control: center(1, 0),
            end: center(1, 1),
        };
        let mut visited = 0;
        assert!(
            arc.advance(0, ONE as i64, |_, _, _, _| {
                visited += 1;
                visited < 2
            })
            .is_none()
        );
    }

    #[test]
    fn forty_five_and_ninety_degree_turns_do_not_reverse() {
        for end in [center(2, 1), center(1, 1)] {
            let arc = CornerArc {
                start: center(0, 0),
                control: center(1, 0),
                end,
            };
            let mut previous = arc.start;
            for index in 1..=256 {
                let position = arc.position(ONE * index / 256);
                assert!(position.x.to_bits() >= previous.x.to_bits());
                assert!(position.y.to_bits() >= previous.y.to_bits());
                previous = position;
            }
            assert_eq!(previous, end);
            assert_eq!(arc.facing(0), straight::facing(arc.start, arc.control));
            assert_eq!(arc.facing(ONE), straight::facing(arc.control, arc.end));
        }
    }

    #[test]
    fn subcurve_control_bounds_cover_sampled_curve() {
        let arc = CornerArc {
            start: center(-1, 2),
            control: center(0, 2),
            end: center(0, 3),
        };
        for segment in 0..SEGMENTS {
            let lo = segment * SEGMENT_T;
            let hi = lo + SEGMENT_T;
            let (min, max) = arc.bounds(lo, hi);
            for sample in 0..=64 {
                let position = arc.position(lo + (hi - lo) * sample / 64);
                assert!((min.x.to_bits()..=max.x.to_bits()).contains(&position.x.to_bits()));
                assert!((min.y.to_bits()..=max.y.to_bits()).contains(&position.y.to_bits()));
            }
        }
    }

    #[test]
    fn all_supported_turn_orientations_advance_along_the_tangent() {
        let directions = [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
        ];
        let from = CellCoord { x: 2, y: 2 };
        for (dx, dy) in directions {
            let turn = CellCoord {
                x: from.x + dx,
                y: from.y + dy,
            };
            for (ex, ey) in directions {
                let next = CellCoord {
                    x: turn.x + ex,
                    y: turn.y + ey,
                };
                let Some(progress) =
                    candidate(from, turn, next, straight::center(from), 1_i64 << 31)
                else {
                    continue;
                };
                let curve = progress.curve;
                let mut t = 0;
                let mut previous = curve.position(t);
                while t < ONE {
                    let advanced = curve
                        .advance(t, (ONE / 32) as i64, |_, _, _, _| true)
                        .unwrap();
                    assert!(advanced.t > t);
                    let tangent_a = lerp(curve.start, curve.control, t);
                    let tangent_b = lerp(curve.control, curve.end, t);
                    let mx = i128::from(advanced.position.x.to_bits())
                        - i128::from(previous.x.to_bits());
                    let my = i128::from(advanced.position.y.to_bits())
                        - i128::from(previous.y.to_bits());
                    let tx = i128::from(tangent_b.x.to_bits()) - i128::from(tangent_a.x.to_bits());
                    let ty = i128::from(tangent_b.y.to_bits()) - i128::from(tangent_a.y.to_bits());
                    assert!(mx * tx + my * ty >= 0, "{from:?} {turn:?} {next:?}");
                    t = advanced.t;
                    previous = advanced.position;
                }
            }
        }
    }
}
