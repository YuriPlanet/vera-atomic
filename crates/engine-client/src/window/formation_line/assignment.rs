// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic piecewise minimum-cost assignment in ground-cell space.

use super::MAX_MEMBERS;
use engine_map::CellCoord;
use engine_render_proto::Handle;

const MAX_PIECE: usize = 128;
const MAX_RELAXATIONS: usize = 16_000_000;

fn piece_size(count: usize) -> usize {
    (MAX_RELAXATIONS / count.max(1)).isqrt().clamp(1, MAX_PIECE)
}

fn travel(a: CellCoord, b: CellCoord) -> i128 {
    let dx = (i64::from(a.x) - i64::from(b.x)).unsigned_abs();
    let dy = (i64::from(a.y) - i64::from(b.y)).unsigned_abs();
    i128::from(14 * dx.min(dy) + 10 * (dx.max(dy) - dx.min(dy)))
}

/// Each piece is exactly optimal for octile travel cost. The full group is
/// partitioned spatially, so its combined solution is not globally optimal.
pub(crate) fn assign(
    units: &[(Handle, CellCoord)],
    cells: &[CellCoord],
) -> Option<Vec<(Handle, CellCoord)>> {
    if units.len() != cells.len() || units.len() > MAX_MEMBERS {
        return None;
    }
    let mut actors = units.to_vec();
    actors.sort_unstable_by_key(|&(handle, _)| handle);
    if actors.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return None;
    }
    let mut unique = cells.to_vec();
    unique.sort_unstable();
    if unique.windows(2).any(|pair| pair[0] == pair[1]) {
        return None;
    }
    let mut result = Vec::with_capacity(units.len());
    let mut work = 0;
    split(
        &mut actors,
        cells,
        piece_size(units.len()),
        &mut work,
        &mut result,
    )?;
    result.sort_unstable_by_key(|&(handle, _)| handle);
    Some(result)
}

fn split(
    units: &mut [(Handle, CellCoord)],
    cells: &[CellCoord],
    limit: usize,
    work: &mut usize,
    result: &mut Vec<(Handle, CellCoord)>,
) -> Option<()> {
    if units.len() <= limit {
        return solve(units, cells, work, result);
    }
    let mid = cells.len() / 2;
    let (first, second) = cells.split_at(mid);
    let sum = |cells: &[CellCoord]| {
        cells.iter().fold((0_i128, 0_i128), |(x, y), cell| {
            (x + i128::from(cell.x), y + i128::from(cell.y))
        })
    };
    let a = sum(first);
    let b = sum(second);
    let axis = (
        b.0 * first.len() as i128 - a.0 * second.len() as i128,
        b.1 * first.len() as i128 - a.1 * second.len() as i128,
    );
    units.select_nth_unstable_by_key(mid, |&(handle, cell)| {
        (
            i128::from(cell.x) * axis.0 + i128::from(cell.y) * axis.1,
            handle,
        )
    });
    let (left, right) = units.split_at_mut(mid);
    split(left, first, limit, work, result)?;
    split(right, second, limit, work, result)
}

/// Shortest augmenting paths for a square bipartite cost matrix.
fn solve(
    units: &[(Handle, CellCoord)],
    cells: &[CellCoord],
    work: &mut usize,
    result: &mut Vec<(Handle, CellCoord)>,
) -> Option<()> {
    let n = units.len();
    if n == 0 {
        return Some(());
    }
    let mut row_dual = vec![0_i128; n + 1];
    let mut col_dual = vec![0_i128; n + 1];
    let mut row_for_col = vec![0_usize; n + 1];
    let mut predecessor = vec![0_usize; n + 1];
    let mut minimum = vec![i128::MAX; n + 1];
    let mut visited = vec![false; n + 1];
    for row in 1..=n {
        row_for_col[0] = row;
        let mut column = 0;
        minimum.fill(i128::MAX);
        visited.fill(false);
        loop {
            visited[column] = true;
            let current = row_for_col[column];
            let mut delta = i128::MAX;
            let mut next = 0;
            for candidate in 1..=n {
                if visited[candidate] {
                    continue;
                }
                *work += 1;
                if *work > MAX_RELAXATIONS {
                    return None;
                }
                let reduced = travel(units[current - 1].1, cells[candidate - 1])
                    - row_dual[current]
                    - col_dual[candidate];
                if reduced < minimum[candidate] {
                    minimum[candidate] = reduced;
                    predecessor[candidate] = column;
                }
                if minimum[candidate] < delta {
                    delta = minimum[candidate];
                    next = candidate;
                }
            }
            for candidate in 0..=n {
                if visited[candidate] {
                    row_dual[row_for_col[candidate]] += delta;
                    col_dual[candidate] -= delta;
                } else if minimum[candidate] != i128::MAX {
                    minimum[candidate] -= delta;
                }
            }
            column = next;
            if row_for_col[column] == 0 {
                break;
            }
        }
        while column != 0 {
            let previous = predecessor[column];
            row_for_col[column] = row_for_col[previous];
            column = previous;
        }
    }
    for column in 1..=n {
        result.push((units[row_for_col[column] - 1].0, cells[column - 1]));
    }
    Some(())
}
