// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Analytic ground surfaces in map coordinates, using Q32.32 throughout.
//!
//! Reference: `vera-mod-base/src/map/corner_heights.rs` describes the shared
//! corner topology, while `vera-mod-base/src/util/lepton.rs` samples retail
//! ground poses. Atomic retains continuous corner geometry for 17/18 instead
//! of the reference pose's constant half level; 19/20 use a half-level plane
//! because the reference corner topology does not define their edges.

const ONE: i64 = 1_i64 << 32;

/// Whether both endpoints of the shared E, S, W or N edge have equal height.
/// Invalid ramp IDs or direction indices never match.
#[must_use]
pub fn matching_edge(a: (i16, u8), b: (i16, u8), direction: usize) -> bool {
    let one = ONE;
    let points = match direction {
        0 => [((one, 0), (0, 0)), ((one, one), (0, one))],
        1 => [((0, one), (0, 0)), ((one, one), (one, 0))],
        2 => [((0, 0), (one, 0)), ((0, one), (one, one))],
        3 => [((0, 0), (0, one)), ((one, 0), (one, one))],
        _ => return false,
    };
    points.into_iter().all(|((ax, ay), (bx, by))| {
        match (
            sample_ramp(a.0, a.1, ax, ay, one),
            sample_ramp(b.0, b.1, bx, by, one),
        ) {
            (Some(a), Some(b)) => a.height == b.height,
            _ => false,
        }
    })
}

/// Absolute world height and signed world-height change per map cell.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RampSample {
    pub height: i64,
    pub gradient_x: i64,
    pub gradient_y: i64,
}

/// Sample a ramp using local map X/Y coordinates in `0..=1` (Q32.32).
/// `level_height` is the caller's world-height step per level (Q32.32).
/// Returns `None` for invalid IDs or coordinates. At a crease the flat side's
/// gradient is used; height remains continuous. IDs 17/18 interpolate the
/// alternating corner heights; 19/20 have only a known constant midpoint.
#[must_use]
pub fn sample_ramp(level: i16, ramp: u8, x: i64, y: i64, level_height: i64) -> Option<RampSample> {
    if !(0..=ONE).contains(&x) || !(0..=ONE).contains(&y) || level_height <= 0 {
        return None;
    }
    // Values below are in units of terrain levels, not world height.
    let (value, gx, gy) = match ramp {
        0 => (0, 0, 0),
        1 => (x, ONE, 0),
        2 => (y, 0, ONE),
        3 => (ONE - x, -ONE, 0),
        4 => (ONE - y, 0, -ONE),
        5..=16 => {
            let (v, dx, dy) = match ramp {
                5 | 9 | 13 => (x + y, ONE, ONE),
                6 | 10 | 14 => (ONE - x + y, -ONE, ONE),
                7 | 11 | 15 => (2 * ONE - x - y, -ONE, -ONE),
                _ => (ONE + x - y, ONE, -ONE),
            };
            let (v, max) = if ramp <= 8 {
                (v - ONE, ONE)
            } else if ramp <= 12 {
                (v, ONE)
            } else {
                (v, 2 * ONE)
            };
            let clipped = ramp <= 12 && (v <= 0 || v >= max);
            (
                v.clamp(0, max),
                if clipped { 0 } else { dx },
                if clipped { 0 } else { dy },
            )
        }
        17 | 18 => {
            let xy2 = ((i128::from(x) * i128::from(y) * 2) >> 32) as i64;
            let value = x + y - xy2;
            let gx = ONE - 2 * y;
            let gy = ONE - 2 * x;
            if ramp == 17 {
                (value, gx, gy)
            } else {
                (ONE - value, -gx, -gy)
            }
        }
        19 | 20 => (ONE / 2, 0, 0),
        _ => return None,
    };
    let scale = |v: i64| (i128::from(v) * i128::from(level_height)) >> 32;
    Some(RampSample {
        height: i64::try_from(i128::from(level) * i128::from(level_height) + scale(value)).ok()?,
        gradient_x: i64::try_from(scale(gx)).ok()?,
        gradient_y: i64::try_from(scale(gy)).ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const LEVEL: i64 = 13_i64 << 27;
    fn sample_ramp(level: i16, ramp: u8, x: i64, y: i64) -> Option<RampSample> {
        super::sample_ramp(level, ramp, x, y, LEVEL)
    }

    #[test]
    fn cardinal_slopes_and_matching_neighbor_edges() {
        for (id, high, low, gradient) in [
            (1, (ONE, ONE / 3), (0, ONE / 3), (LEVEL, 0)),
            (2, (ONE / 3, ONE), (ONE / 3, 0), (0, LEVEL)),
            (3, (0, ONE / 3), (ONE, ONE / 3), (-LEVEL, 0)),
            (4, (ONE / 3, 0), (ONE / 3, ONE), (0, -LEVEL)),
        ] {
            let upper = sample_ramp(0, id, high.0, high.1).unwrap();
            let lower = sample_ramp(0, id, low.0, low.1).unwrap();
            let mid = sample_ramp(0, id, ONE / 2, ONE / 2).unwrap();
            assert_eq!(upper.height, sample_ramp(1, 0, 0, 0).unwrap().height);
            assert_eq!(lower.height, sample_ramp(0, 0, 0, 0).unwrap().height);
            assert_eq!((mid.gradient_x, mid.gradient_y), gradient);
        }
    }

    #[test]
    fn corner_slope_seams_and_all_ids_are_valid() {
        for v in [0, ONE / 4, ONE / 2, 3 * ONE / 4, ONE] {
            assert_eq!(
                sample_ramp(0, 5, ONE, v).unwrap().height,
                sample_ramp(0, 2, 0, v).unwrap().height
            );
            assert_eq!(
                sample_ramp(0, 17, ONE, v).unwrap().height,
                sample_ramp(0, 4, 0, v).unwrap().height
            );
        }
        for id in 0..=20 {
            assert!(sample_ramp(0, id, ONE / 2, ONE / 2).is_some());
        }
        assert!(sample_ramp(0, 21, 0, 0).is_none());
        assert!(sample_ramp(0, 0, -1, 0).is_none());
        assert!(super::sample_ramp(0, 0, 0, 0, 0).is_none());
        assert!(super::sample_ramp(i16::MAX, 0, 0, 0, i64::MAX).is_none());
        assert_eq!(sample_ramp(0, 13, 0, 0).unwrap().gradient_x, LEVEL);
        assert_eq!(sample_ramp(0, 13, ONE, ONE).unwrap().gradient_y, LEVEL);
    }

    #[test]
    fn inside_and_outside_corner_ramps_share_their_matching_edges() {
        for v in [0, ONE / 4, ONE / 2, 3 * ONE / 4, ONE] {
            // A raised south-east corner joins the northward slope on its east edge.
            assert_eq!(
                sample_ramp(0, 5, ONE, v).unwrap().height,
                sample_ramp(0, 2, 0, v).unwrap().height
            );
            // A low north-west corner joins the eastward slope on its north edge.
            assert_eq!(
                sample_ramp(0, 9, v, 0).unwrap().height,
                sample_ramp(0, 1, v, ONE).unwrap().height
            );
            // Alternating corners join linear slopes on their full edge.
            assert_eq!(
                sample_ramp(0, 18, 0, v).unwrap().height,
                sample_ramp(0, 4, ONE, v).unwrap().height
            );
            // The other three rotations have the same compatible linear edges.
            for (ramp, x, y, neighbor, nx, ny) in [
                (5, v, ONE, 1, v, 0),
                (6, 0, v, 2, ONE, v),
                (6, v, ONE, 3, v, 0),
                (7, 0, v, 4, ONE, v),
                (7, v, 0, 3, v, ONE),
                (8, ONE, v, 4, 0, v),
                (8, v, 0, 1, v, ONE),
                (9, 0, v, 2, ONE, v),
                (10, ONE, v, 2, 0, v),
                (10, v, 0, 3, v, ONE),
                (11, ONE, v, 4, 0, v),
                (11, v, ONE, 3, v, 0),
                (12, 0, v, 4, ONE, v),
                (12, v, ONE, 1, v, 0),
            ] {
                assert_eq!(
                    sample_ramp(0, ramp, x, y).unwrap().height,
                    sample_ramp(0, neighbor, nx, ny).unwrap().height,
                    "ramp {ramp}"
                );
            }
        }
        for ramp in [19, 20] {
            let a = sample_ramp(2, ramp, 0, ONE / 3).unwrap();
            let b = sample_ramp(2, ramp, ONE, 2 * ONE / 3).unwrap();
            assert_eq!(a, b);
            assert_eq!(a.height, 2 * LEVEL + LEVEL / 2);
            assert_eq!((a.gradient_x, a.gradient_y), (0, 0));
        }
    }
}
