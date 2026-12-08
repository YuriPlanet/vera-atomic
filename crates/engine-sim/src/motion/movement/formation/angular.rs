// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded same-ring direction preference for compact group fallback.
use super::*;
use engine_map::CellBounds;
pub(super) const LIMIT: usize = FORMATION_LIMIT / 16;

pub(super) fn worth_attempting(actors: usize) -> bool {
    actors
        .checked_mul(actors)
        .is_some_and(|work| work < FORMATION_LIMIT)
}

pub(super) fn ring(
    bounds: CellBounds,
    target: CellCoord,
    direction: (i64, i64),
    radius: usize,
    checked: &mut usize,
    limit: usize,
) -> Result<Vec<CellCoord>, ()> {
    let radius = i64::try_from(radius).map_err(|_| ())?;
    let min = bounds.min();
    let min_x = i64::from(min.x);
    let max_x = min_x + i64::try_from(bounds.width()).map_err(|_| ())? - 1;
    let min_y = i64::from(min.y);
    let max_y = min_y + i64::try_from(bounds.height()).map_err(|_| ())? - 1;
    let mut cells = Vec::new();
    let low = (-radius).max(min_x - i64::from(target.x));
    let high = radius.min(max_x - i64::from(target.x));
    for x in low..=high {
        let y = radius - x.abs();
        for y in [y, -y].into_iter().take(if y == 0 { 1 } else { 2 }) {
            if *checked >= limit {
                return Err(());
            }
            *checked += 1;
            let absolute_y = i64::from(target.y) + y;
            if absolute_y < min_y || absolute_y > max_y {
                continue;
            }
            let absolute_x = i64::from(target.x) + x;
            let cell = CellCoord {
                x: i32::try_from(absolute_x).map_err(|_| ())?,
                y: i32::try_from(absolute_y).map_err(|_| ())?,
            };
            let dot =
                i128::from(x) * i128::from(direction.0) + i128::from(y) * i128::from(direction.1);
            let length = ((i128::from(x) * i128::from(x) + i128::from(y) * i128::from(y)) as u128
                * 1_048_576)
                .isqrt()
                .max(1) as i128;
            cells.push((dot < 0, -(dot * 1024 / length), cell.y, cell.x, cell));
        }
    }
    let comparison_budget = cells
        .len()
        .saturating_mul((usize::BITS - cells.len().max(1).leading_zeros()) as usize)
        .saturating_mul(2);
    if limit.saturating_sub(*checked) < comparison_budget {
        return Err(());
    }
    *checked += comparison_budget;
    cells.sort_unstable_by_key(|&(negative, score, y, x, _)| (negative, score, y, x));
    Ok(cells.into_iter().map(|(_, _, _, _, cell)| cell).collect())
}
