// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded geometric finishing. Grid rewrites retain adjacent steps and ray shortcuts
//! are proved separately, because their executor crosses the cells in a different order.

use crate::movement::straight;
use engine_map::CellCoord;
use engine_schema::PathSmoothing;
use std::collections::VecDeque;

pub(crate) const SMOOTH_LIMIT: usize = 4096;
type Direction = (i32, i32);

fn direction(from: CellCoord, to: CellCoord) -> Direction {
    (
        (i64::from(to.x) - i64::from(from.x)).signum() as i32,
        (i64::from(to.y) - i64::from(from.y)).signum() as i32,
    )
}

fn advance(cell: CellCoord, (x, y): Direction) -> CellCoord {
    // Rewrites stay within the input run's coordinate bounds.
    CellCoord {
        x: cell.x + x,
        y: cell.y + y,
    }
}

fn spend(remaining: &mut usize) -> bool {
    if let Some(left) = remaining.checked_sub(1) {
        *remaining = left;
        true
    } else {
        false
    }
}

fn legal_run(
    from: &mut CellCoord,
    direction: Direction,
    count: usize,
    remaining: &mut usize,
    legal: &mut impl FnMut(CellCoord, CellCoord) -> bool,
) -> bool {
    (0..count).all(|_| {
        let next = advance(*from, direction);
        let open = spend(remaining) && legal(*from, next);
        *from = next;
        open
    })
}

fn run_end(
    path: &VecDeque<CellCoord>,
    start: usize,
    heading: Direction,
    remaining: &mut usize,
) -> usize {
    let mut end = start + 1;
    while end < path.len() && spend(remaining) && direction(path[end - 1], path[end]) == heading {
        end += 1;
    }
    end
}

fn finish(path: &mut VecDeque<CellCoord>, mut read: usize, mut write: usize) {
    while read < path.len() {
        path[write] = path[read];
        write += 1;
        read += 1;
    }
    path.truncate(write);
}

/// Replace equal suffix/prefix lengths around an orthogonal bend. Shrinking the
/// candidate also shifts its origin along the first leg, so a failed long
/// diagonal does not rule out a shorter fold.
fn smooth_corners(
    start: CellCoord,
    path: &mut VecDeque<CellCoord>,
    remaining: &mut usize,
    legal: &mut impl FnMut(CellCoord, CellCoord) -> bool,
) {
    let (mut read, mut write, mut anchor) = (0, 0, start);
    while read + 1 < path.len() && spend(remaining) {
        let first = direction(anchor, path[read]);
        let middle = run_end(path, read, first, remaining);
        let mut paired = 0;
        let mut diagonal = (0, 0);
        if middle < path.len() {
            let second = direction(path[middle - 1], path[middle]);
            if first.0.abs() + first.1.abs() == 1
                && second.0.abs() + second.1.abs() == 1
                && first.0 * second.0 + first.1 * second.1 == 0
            {
                let end = run_end(path, middle, second, remaining);
                diagonal = (first.0 + second.0, first.1 + second.1);
                for pairs in (1..=(middle - read).min(end - middle)).rev() {
                    if *remaining == 0 {
                        break;
                    }
                    let begin = middle - pairs;
                    let mut from = if begin == read {
                        anchor
                    } else {
                        path[begin - 1]
                    };
                    if legal_run(&mut from, diagonal, pairs, remaining, legal) {
                        paired = pairs;
                        break;
                    }
                }
            }
        }
        while read < middle - paired {
            anchor = path[read];
            path[write] = anchor;
            read += 1;
            write += 1;
        }
        for _ in 0..paired {
            anchor = advance(anchor, diagonal);
            path[write] = anchor;
            write += 1;
        }
        read = middle + paired;
    }
    finish(path, read, write);
}

/// Return the exclusive end of a run that never reverses either axis.
fn monotone_end(
    anchor: CellCoord,
    path: &VecDeque<CellCoord>,
    start: usize,
    remaining: &mut usize,
) -> usize {
    let (mut end, mut last, mut sign) = (start, anchor, (0, 0));
    while end < path.len() && spend(remaining) {
        let step = direction(last, path[end]);
        if step.0 * sign.0 < 0 || step.1 * sign.1 < 0 {
            break;
        }
        if step.0 != 0 {
            sign.0 = step.0;
        }
        if step.1 != 0 {
            sign.1 = step.1;
        }
        last = path[end];
        end += 1;
    }
    end
}

fn optimize_straight_segments(
    start: CellCoord,
    path: &mut VecDeque<CellCoord>,
    remaining: &mut usize,
    legal: &mut impl FnMut(CellCoord, CellCoord) -> bool,
) {
    let (mut read, mut write, mut anchor) = (0, 0, start);
    while read + 1 < path.len() && *remaining > 0 {
        let end = monotone_end(anchor, path, read, remaining);
        let goal = path[end - 1];
        let dx = goal.x.abs_diff(anchor.x);
        let dy = goal.y.abs_diff(anchor.y);
        let diagonal = direction(anchor, goal);
        let cardinal = if dx > dy {
            (diagonal.0, 0)
        } else {
            (0, diagonal.1)
        };
        let legs = [
            (diagonal, dx.min(dy) as usize),
            (cardinal, dx.abs_diff(dy) as usize),
        ];
        let mut optimized = false;
        if dx != 0 && dy != 0 {
            for order in [[legs[0], legs[1]], [legs[1], legs[0]]] {
                let mut from = anchor;
                if order
                    .into_iter()
                    .all(|(heading, count)| legal_run(&mut from, heading, count, remaining, legal))
                {
                    for (heading, count) in order {
                        for _ in 0..count {
                            anchor = advance(anchor, heading);
                            path[write] = anchor;
                            write += 1;
                        }
                    }
                    optimized = true;
                    break;
                }
            }
        }
        if !optimized {
            for i in read..end {
                path[write] = path[i];
                write += 1;
            }
            anchor = goal;
        }
        read = end;
    }
    finish(path, read, write);
}

fn shortcut_rays(
    start: CellCoord,
    path: &mut VecDeque<CellCoord>,
    remaining: &mut usize,
    legal: &mut impl FnMut(CellCoord, CellCoord) -> bool,
) {
    let (mut read, mut write, mut anchor) = (0, 0, start);
    while read + 1 < path.len() && *remaining > 0 {
        let end = monotone_end(anchor, path, read, remaining);
        let mut best = read;
        // A ray to an earlier node has a different slope, so validity need
        // not be monotone. Try longest first under the shared work budget.
        for candidate in (read + 1..end).rev() {
            if *remaining == 0 {
                break;
            }
            if straight::trace(
                straight::center(anchor),
                straight::center(path[candidate]),
                remaining,
                &mut *legal,
            ) {
                best = candidate;
                break;
            }
        }
        anchor = path[best];
        path[write] = anchor;
        write += 1;
        read = best + 1;
    }
    finish(path, read, write);
}

pub(crate) fn smooth_path(
    start: CellCoord,
    mode: PathSmoothing,
    remaining: &mut usize,
    mut legal: impl FnMut(CellCoord, CellCoord) -> bool,
    path: &mut VecDeque<CellCoord>,
) {
    match mode {
        PathSmoothing::Octile => {
            smooth_corners(start, path, remaining, &mut legal);
            optimize_straight_segments(start, path, remaining, &mut legal);
        }
        PathSmoothing::DirectRay => shortcut_rays(start, path, remaining, &mut legal),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn cell(x: i32, y: i32) -> CellCoord {
        CellCoord { x, y }
    }

    #[test]
    fn folds_a_shorter_prefix_when_the_full_fold_is_blocked() {
        let mut path = VecDeque::from([
            cell(1, 0),
            cell(2, 0),
            cell(3, 0),
            cell(3, 1),
            cell(3, 2),
            cell(3, 3),
        ]);
        smooth_corners(cell(0, 0), &mut path, &mut 100, &mut |_, to| {
            to != cell(2, 2)
        });
        assert_eq!(
            path,
            VecDeque::from([cell(1, 0), cell(2, 1), cell(3, 2), cell(3, 3)])
        );
    }

    #[test]
    fn octile_groups_diagonal_and_cardinal_steps() {
        let mut path = VecDeque::from([
            cell(1, 1),
            cell(2, 1),
            cell(3, 2),
            cell(4, 2),
            cell(5, 3),
            cell(6, 3),
        ]);
        smooth_path(
            cell(0, 0),
            PathSmoothing::Octile,
            &mut 100,
            |_, _| true,
            &mut path,
        );
        assert_eq!(
            path,
            VecDeque::from([
                cell(1, 1),
                cell(2, 2),
                cell(3, 3),
                cell(4, 3),
                cell(5, 3),
                cell(6, 3),
            ])
        );
    }

    #[test]
    fn direct_ray_takes_longest_clear_prefix() {
        let mut path = VecDeque::from([cell(0, 1), cell(1, 1), cell(2, 1), cell(3, 1)]);
        smooth_path(
            cell(0, 0),
            PathSmoothing::DirectRay,
            &mut 100,
            |from, to| (from, to) != (cell(1, 0), cell(2, 1)),
            &mut path,
        );
        assert_eq!(path, VecDeque::from([cell(2, 1), cell(3, 1)]));
    }

    #[test]
    fn exhausted_budget_keeps_unprocessed_suffix() {
        let mut path: VecDeque<_> = (1..512).map(|x| cell(x, 0)).collect();
        let original = path.clone();
        for mode in [PathSmoothing::Octile, PathSmoothing::DirectRay] {
            let mut budget = 24;
            smooth_path(cell(0, 0), mode, &mut budget, |_, _| true, &mut path);
            assert_eq!(budget, 0);
            assert_eq!(path, original);
        }
    }
}
