// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Integer direction probes around an authored group destination.

pub(super) fn offset(dx: i64, dy: i64, step: u16) -> (i64, i64) {
    let (dx, dy) = direction(dx, dy);
    if dx == 0 && dy == 0 {
        return (0, 0);
    }
    // Retain fractional precision while avoiding floating point and overflow.
    let square = (i128::from(dx) * i128::from(dx) + i128::from(dy) * i128::from(dy)) as u128;
    let length = (square * 1_048_576).isqrt() as i128;
    let round = |v: i64| {
        let numerator = i128::from(v) * i128::from(step) * 1024;
        let magnitude = (numerator.abs() + length / 2) / length;
        (magnitude * numerator.signum()) as i64
    };
    (round(dx), round(dy))
}

pub(super) fn direction_key(dx: i64, dy: i64, width: usize, height: usize) -> Option<u32> {
    let (x, y) = direction(dx, dy);
    let width = i64::try_from(width).ok()?;
    let height = i64::try_from(height).ok()?;
    let stride = width.checked_mul(2)?.checked_sub(1)?;
    let column = x.checked_add(width - 1)?;
    let row = y.checked_add(height - 1)?;
    if column < 0 || column >= stride || row < 0 || row >= height * 2 - 1 {
        return None;
    }
    u32::try_from(row.checked_mul(stride)?.checked_add(column)?).ok()
}

fn direction(dx: i64, dy: i64) -> (i64, i64) {
    let (mut a, mut b) = (dx.unsigned_abs(), dy.unsigned_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let divisor = a.max(1) as i64;
    (dx / divisor, dy / divisor)
}

#[cfg(test)]
mod tests {
    use super::offset;

    #[test]
    fn direction_is_normalized_and_symmetric() {
        assert_eq!(offset(100, 0, 2), (2, 0));
        assert_eq!(offset(100, 100, 2), (1, 1));
        assert_eq!(offset(-100, -100, 2), (-1, -1));
        assert_eq!(offset(0, 0, 6), (0, 0));
        assert_eq!(offset(1, 2, 109), offset(10, 20, 109));
    }
}
