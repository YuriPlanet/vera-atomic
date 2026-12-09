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
    legal: &mut impl FnMut(CellCoord, CellCoord) -> Option<u64>,
) -> Option<u64> {
    let mut extra = 0_u64;
    for _ in 0..count {
        let next = advance(*from, direction);
        if !spend(remaining) {
            return None;
        }
        extra = extra.saturating_add(legal(*from, next)?);
        *from = next;
    }
    Some(extra)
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

/// Replace equal suffix/prefix lengths around a 90-degree bend. Shrinking the
/// candidate also shifts its origin along the first leg, so a failed long
/// diagonal does not rule out a shorter fold.
fn smooth_corners(
    start: CellCoord,
    path: &mut VecDeque<CellCoord>,
    remaining: &mut usize,
    costs: (u32, u32, u32),
    legal: &mut impl FnMut(CellCoord, CellCoord) -> Option<u64>,
) {
    let (mut read, mut write, mut anchor) = (0, 0, start);
    while read + 1 < path.len() && spend(remaining) {
        let first = direction(anchor, path[read]);
        let middle = run_end(path, read, first, remaining);
        let mut paired = 0;
        let mut replacement = (0, 0);
        let mut replacement_steps = 0;
        if middle < path.len() {
            let second = direction(path[middle - 1], path[middle]);
            if first.0 * second.0 + first.1 * second.1 == 0
                && first.0.abs() + first.1.abs() == second.0.abs() + second.1.abs()
                && first != (0, 0)
            {
                let end = run_end(path, middle, second, remaining);
                let sum = (first.0 + second.0, first.1 + second.1);
                replacement = (sum.0.signum(), sum.1.signum());
                replacement_steps = sum.0.abs().max(sum.1.abs()) as usize;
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
                    let before = if begin > read {
                        Some(first)
                    } else if write > 1 {
                        Some(direction(path[write - 2], anchor))
                    } else if write == 1 {
                        Some(direction(start, anchor))
                    } else {
                        None
                    };
                    let last = middle + pairs - 1;
                    let after =
                        (last + 1 < path.len()).then(|| direction(path[last], path[last + 1]));
                    let old_turns = 1
                        + usize::from(before.is_some_and(|v| v != first))
                        + usize::from(after.is_some_and(|v| v != second));
                    let new_turns = usize::from(before.is_some_and(|v| v != replacement))
                        + usize::from(after.is_some_and(|v| v != replacement));
                    let step_cost = |d: Direction| {
                        u64::from(if d.0 != 0 && d.1 != 0 {
                            costs.1
                        } else {
                            costs.0
                        })
                    };
                    let old_cost = (pairs as u64)
                        .saturating_mul(step_cost(first).saturating_add(step_cost(second)))
                        .saturating_add((old_turns as u64).saturating_mul(u64::from(costs.2)));
                    let new_cost = (pairs as u64)
                        .saturating_mul(replacement_steps as u64)
                        .saturating_mul(step_cost(replacement))
                        .saturating_add((new_turns as u64).saturating_mul(u64::from(costs.2)));
                    if new_cost > old_cost {
                        continue;
                    }
                    if legal_run(
                        &mut from,
                        replacement,
                        pairs * replacement_steps,
                        remaining,
                        legal,
                    )
                    .is_some_and(|extra| new_cost.saturating_add(extra) <= old_cost)
                    {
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
        for _ in 0..paired * replacement_steps {
            anchor = advance(anchor, replacement);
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

fn distance_squared(a: CellCoord, b: CellCoord) -> u128 {
    let x = i128::from(a.x) - i128::from(b.x);
    let y = i128::from(a.y) - i128::from(b.y);
    (x * x + y * y) as u128
}

/// Try reconnecting a detour only after it has moved away and returned to an
/// earlier target distance. All scans and candidate crossings share one budget.
fn reconnect_detours(
    start: CellCoord,
    path: &mut VecDeque<CellCoord>,
    remaining: &mut usize,
    costs: (u32, u32, u32),
    legal: &mut impl FnMut(CellCoord, CellCoord) -> Option<u64>,
) {
    // Reserve half for the normal monotone finishing pass. In particular, a
    // long route with no detour must not consume all of its opportunity to
    // group straight segments.
    let allowance = *remaining / 2;
    *remaining -= allowance;
    let mut budget = allowance;
    reconnect_detours_bounded(start, path, &mut budget, costs, legal);
    *remaining += budget;
}

fn reconnect_detours_bounded(
    start: CellCoord,
    path: &mut VecDeque<CellCoord>,
    remaining: &mut usize,
    costs: (u32, u32, u32),
    legal: &mut impl FnMut(CellCoord, CellCoord) -> Option<u64>,
) {
    const REJOIN_LOOKAHEAD: usize = 32;
    let Some(&target) = path.back() else { return };
    let (mut read, mut write, mut anchor) = (0, 0, start);
    while read + 1 < path.len() && *remaining > 0 {
        let mut nearest = distance_squared(anchor, target);
        let mut moved_away = false;
        let mut end = read;
        let mut candidate = None;
        let mut first_rejoin = None;
        while end < path.len() && spend(remaining) {
            let distance = distance_squared(path[end], target);
            if distance > nearest {
                moved_away = true;
            } else {
                if moved_away {
                    candidate = Some(end);
                    first_rejoin.get_or_insert(end);
                }
                nearest = distance;
            }
            end += 1;
            if first_rejoin.is_some_and(|first| end - first >= REJOIN_LOOKAHEAD) {
                break;
            }
        }
        // If the remaining tail never moved away and reapproached, no later
        // anchor can discover such a detour in this suffix.
        if candidate.is_none() {
            break;
        }
        let mut replacement = None;
        if let Some(end) = candidate {
            for last in (read + 1..=end).rev() {
                if !spend(remaining) {
                    break;
                }
                let goal = path[last];
                let dx = goal.x.abs_diff(anchor.x) as usize;
                let dy = goal.y.abs_diff(anchor.y) as usize;
                let diagonal_count = dx.min(dy);
                let cardinal_count = dx.abs_diff(dy);
                // A diagonal costs at most two cardinal steps. This bound
                // proves the replacement base cost cannot exceed the input.
                if diagonal_count
                    .saturating_mul(2)
                    .saturating_add(cardinal_count)
                    > last - read + 1
                {
                    continue;
                }
                let diagonal = direction(anchor, goal);
                let cardinal = if dx > dy {
                    (diagonal.0, 0)
                } else {
                    (0, diagonal.1)
                };
                let legs = [(diagonal, diagonal_count), (cardinal, cardinal_count)];
                let before = if write > 1 {
                    Some(direction(path[write - 2], anchor))
                } else if write == 1 {
                    Some(direction(start, anchor))
                } else {
                    None
                };
                let after = (last + 1 < path.len()).then(|| direction(path[last], path[last + 1]));
                let (mut previous, mut point, mut old_turns) = (before, anchor, 0_usize);
                let mut old_steps = 0_u64;
                let mut complete = true;
                for &cell in path.iter().take(last + 1).skip(read) {
                    if !spend(remaining) {
                        complete = false;
                        break;
                    }
                    let next = direction(point, cell);
                    old_steps =
                        old_steps.saturating_add(u64::from(if next.0 != 0 && next.1 != 0 {
                            costs.1
                        } else {
                            costs.0
                        }));
                    old_turns += usize::from(previous.is_some_and(|heading| heading != next));
                    previous = Some(next);
                    point = cell;
                }
                if !complete {
                    break;
                }
                old_turns += usize::from(after.is_some_and(|heading| previous != Some(heading)));
                let old_cost =
                    old_steps.saturating_add((old_turns as u64).saturating_mul(u64::from(costs.2)));
                for order in [[legs[0], legs[1]], [legs[1], legs[0]]] {
                    let mut previous = before;
                    let mut new_turns = 0;
                    for (heading, count) in order {
                        if count > 0 {
                            new_turns += usize::from(previous.is_some_and(|v| v != heading));
                            previous = Some(heading);
                        }
                    }
                    new_turns +=
                        usize::from(after.is_some_and(|heading| previous != Some(heading)));
                    let new_cost = (diagonal_count as u64)
                        .saturating_mul(u64::from(costs.1))
                        .saturating_add((cardinal_count as u64).saturating_mul(u64::from(costs.0)))
                        .saturating_add((new_turns as u64).saturating_mul(u64::from(costs.2)));
                    if new_cost > old_cost {
                        continue;
                    }
                    let mut from = anchor;
                    let extra = order.into_iter().try_fold(0_u64, |sum, (heading, count)| {
                        legal_run(&mut from, heading, count, remaining, legal)
                            .map(|extra| sum.saturating_add(extra))
                    });
                    if extra.is_some_and(|extra| new_cost.saturating_add(extra) <= old_cost) {
                        replacement = Some((last, order));
                        break;
                    }
                }
                if replacement.is_some() || *remaining == 0 {
                    break;
                }
            }
        }
        if let Some((last, order)) = replacement {
            for (heading, count) in order {
                for _ in 0..count {
                    anchor = advance(anchor, heading);
                    path[write] = anchor;
                    write += 1;
                }
            }
            read = last + 1;
        } else {
            anchor = path[read];
            path[write] = anchor;
            write += 1;
            read += 1;
        }
    }
    finish(path, read, write);
}

fn optimize_straight_segments(
    start: CellCoord,
    path: &mut VecDeque<CellCoord>,
    remaining: &mut usize,
    costs: (u32, u32, u32),
    legal: &mut impl FnMut(CellCoord, CellCoord) -> Option<u64>,
) {
    reconnect_detours(start, path, remaining, costs, legal);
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
        let before = if write > 1 {
            Some(direction(path[write - 2], anchor))
        } else if write == 1 {
            Some(direction(start, anchor))
        } else {
            None
        };
        let after = (end < path.len()).then(|| direction(goal, path[end]));
        let step_cost = |d: Direction| {
            u64::from(if d.0 != 0 && d.1 != 0 {
                costs.1
            } else {
                costs.0
            })
        };
        let (mut previous, mut point, mut original_cost, mut complete) =
            (before, anchor, 0_u64, true);
        for &cell in path.iter().take(end).skip(read) {
            if !spend(remaining) {
                complete = false;
                break;
            }
            let next = direction(point, cell);
            original_cost = original_cost.saturating_add(step_cost(next));
            if previous.is_some_and(|heading| heading != next) {
                original_cost = original_cost.saturating_add(u64::from(costs.2));
            }
            previous = Some(next);
            point = cell;
        }
        if after.is_some_and(|heading| previous != Some(heading)) {
            original_cost = original_cost.saturating_add(u64::from(costs.2));
        }
        let mut optimized = false;
        if complete && dx != 0 && dy != 0 {
            for order in [[legs[0], legs[1]], [legs[1], legs[0]]] {
                let (mut previous, mut new_cost) = (before, 0_u64);
                for (heading, count) in order {
                    if count == 0 {
                        continue;
                    }
                    new_cost =
                        new_cost.saturating_add(step_cost(heading).saturating_mul(count as u64));
                    if previous.is_some_and(|old| old != heading) {
                        new_cost = new_cost.saturating_add(u64::from(costs.2));
                    }
                    previous = Some(heading);
                }
                if after.is_some_and(|heading| previous != Some(heading)) {
                    new_cost = new_cost.saturating_add(u64::from(costs.2));
                }
                if new_cost > original_cost {
                    continue;
                }
                let mut from = anchor;
                let extra = order.into_iter().try_fold(0_u64, |sum, (heading, count)| {
                    legal_run(&mut from, heading, count, remaining, legal)
                        .map(|extra| sum.saturating_add(extra))
                });
                if extra.is_some_and(|extra| new_cost.saturating_add(extra) <= original_cost) {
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
    legal: &mut impl FnMut(CellCoord, CellCoord) -> Option<u64>,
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
                |from, to| legal(from, to) == Some(0),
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
    costs: (u32, u32, u32),
    mut legal: impl FnMut(CellCoord, CellCoord) -> Option<u64>,
    path: &mut VecDeque<CellCoord>,
) {
    match mode {
        PathSmoothing::Octile => {
            smooth_corners(start, path, remaining, costs, &mut legal);
            optimize_straight_segments(start, path, remaining, costs, &mut legal);
        }
        PathSmoothing::DirectRay => shortcut_rays(start, path, remaining, &mut legal),
    }
}

#[cfg(test)]
#[path = "smooth_tests.rs"]
mod tests;
