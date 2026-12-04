// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded unique destination generation over the map rectangle.

use super::MAX_MEMBERS;
use engine_map::CellCoord;

/// Preserve valid distinct seeds first, then fill duplicates and blocked seeds
/// by deterministic multi-source expansion. No cell is checked twice. The
/// returned list is complete and unique, or the entire request fails.
pub(crate) fn unique_cells(
    seeds: &[CellCoord],
    count: usize,
    bounds: (CellCoord, CellCoord),
    mut valid: impl FnMut(CellCoord) -> bool,
) -> Option<Vec<CellCoord>> {
    if seeds.len() != count || count > MAX_MEMBERS {
        return None;
    }
    if count == 0 {
        return Some(Vec::new());
    }
    let (min, max) = bounds;
    let width = i64::from(max.x) - i64::from(min.x) + 1;
    let height = i64::from(max.y) - i64::from(min.y) + 1;
    if !(1..=512).contains(&width) || !(1..=512).contains(&height) {
        return None;
    }
    let width = width as usize;
    let height = height as usize;
    let index = |cell: CellCoord| {
        let x = i64::from(cell.x) - i64::from(min.x);
        let y = i64::from(cell.y) - i64::from(min.y);
        (x >= 0 && y >= 0 && x < width as i64 && y < height as i64)
            .then(|| y as usize * width + x as usize)
    };
    let coord = |index: usize| CellCoord {
        x: (i64::from(min.x) + (index % width) as i64) as i32,
        y: (i64::from(min.y) + (index / width) as i64) as i32,
    };
    let mut seen = vec![false; width * height];
    let mut queue = Vec::new();
    let mut result = vec![None; count];
    for (i, &seed) in seeds.iter().enumerate() {
        let seed = CellCoord {
            x: seed.x.clamp(min.x, max.x),
            y: seed.y.clamp(min.y, max.y),
        };
        let index = index(seed)?;
        if !seen[index] {
            seen[index] = true;
            queue.push(index);
            if valid(seed) {
                result[i] = Some(seed);
            }
        }
    }
    let holes: Vec<usize> = result
        .iter()
        .enumerate()
        .filter_map(|(i, cell)| cell.is_none().then_some(i))
        .collect();
    let mut filled = 0;
    let directions = [
        (1_i32, 0_i32),
        (0, 1),
        (-1, 0),
        (0, -1),
        (1, 1),
        (-1, 1),
        (-1, -1),
        (1, -1),
    ];
    let mut head = 0;
    while filled < holes.len() && head < queue.len() {
        let current = coord(queue[head]);
        head += 1;
        for (dx, dy) in directions {
            let (Some(x), Some(y)) = (current.x.checked_add(dx), current.y.checked_add(dy)) else {
                continue;
            };
            let next = CellCoord { x, y };
            let Some(index) = index(next) else { continue };
            if seen[index] {
                continue;
            }
            seen[index] = true;
            queue.push(index);
            if valid(next) {
                result[holes[filled]] = Some(next);
                filled += 1;
                if filled == holes.len() {
                    break;
                }
            }
        }
    }
    result.into_iter().collect()
}
