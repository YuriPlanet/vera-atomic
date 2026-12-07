// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, collision-checked shortcuts over a complete adjacent-cell path.

use super::SearchProfile;
use crate::movement::straight;
use engine_map::{CellCoord, StaticMap};
use std::collections::VecDeque;

pub(super) const SMOOTH_LIMIT: usize = 4096;

pub(crate) fn smooth_path(
    map: &StaticMap,
    start: CellCoord,
    profile: &SearchProfile<'_>,
    mut occupied: impl FnMut(CellCoord) -> bool,
    edge_ok: impl Fn(CellCoord, CellCoord) -> bool,
    path: &mut VecDeque<CellCoord>,
) -> usize {
    let mut remaining = SMOOTH_LIMIT;
    let (mut read, mut write, mut anchor) = (0, 0, start);
    // Eliminate cardinal right-angle turns through a legal free diagonal.
    while read < path.len() && remaining > 0 {
        remaining -= 1;
        let turn = path[read];
        let mut chosen = turn;
        if read + 1 < path.len() {
            let next = path[read + 1];
            let first = (
                i64::from(turn.x) - i64::from(anchor.x),
                i64::from(turn.y) - i64::from(anchor.y),
            );
            let second = (
                i64::from(next.x) - i64::from(turn.x),
                i64::from(next.y) - i64::from(turn.y),
            );
            if first.0.abs() + first.1.abs() == 1
                && second.0.abs() + second.1.abs() == 1
                && first.0 * second.0 + first.1 * second.1 == 0
                && edge_ok(anchor, next)
                && straight::open_cross_configured(
                    map,
                    anchor,
                    next,
                    profile.surfaces,
                    profile.speed_by_land,
                    (profile.nav_clearance, profile.corner_mode),
                    &mut occupied,
                )
            {
                chosen = next;
                read += 1;
            }
        }
        path[write] = chosen;
        write += 1;
        anchor = chosen;
        read += 1;
    }
    while read < path.len() {
        path[write] = path[read];
        write += 1;
        read += 1;
    }
    path.truncate(write);
    let (mut read, mut write, mut anchor) = (0, 0, start);
    // Find a maximal monotone run, then prove the whole direct segment.
    // Both candidate inspection and ray traversal consume the shared budget.
    while read < path.len() && remaining > 0 {
        let (mut end, mut prev, mut sx, mut sy) = (read, anchor, 0_i64, 0_i64);
        while end < path.len() && remaining > 0 {
            remaining -= 1;
            let point = path[end];
            let dx = (i64::from(point.x) - i64::from(prev.x)).signum();
            let dy = (i64::from(point.y) - i64::from(prev.y)).signum();
            if (dx != 0 && sx != 0 && dx != sx) || (dy != 0 && sy != 0 && dy != sy) {
                break;
            }
            if dx != 0 {
                sx = dx;
            }
            if dy != 0 {
                sy = dy;
            }
            prev = point;
            end += 1;
        }
        let mut best = read;
        if end > read + 1
            && remaining > 0
            && straight::trace(
                straight::center(anchor),
                straight::center(path[end - 1]),
                &mut remaining,
                |from, to| {
                    edge_ok(from, to)
                        && straight::open_cross_configured(
                            map,
                            from,
                            to,
                            profile.surfaces,
                            profile.speed_by_land,
                            (profile.nav_clearance, profile.corner_mode),
                            &mut occupied,
                        )
                },
            )
        {
            best = end - 1;
        }
        anchor = path[best];
        path[write] = anchor;
        write += 1;
        read = best + 1;
    }
    while read < path.len() {
        path[write] = path[read];
        write += 1;
        read += 1;
    }
    path.truncate(write);
    SMOOTH_LIMIT - remaining
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::TerrainCell;

    fn cell(x: i32, y: i32) -> CellCoord {
        CellCoord { x, y }
    }

    fn ground() -> TerrainCell {
        TerrainCell {
            height: 0,
            blocked: false,
            edges: 15,
            land_type: 0,
        }
    }

    #[test]
    fn shortcuts_keep_obstacles_and_dynamic_blockers_out_of_each_segment() {
        let map = StaticMap::from_cells(
            (0..5)
                .flat_map(|x| {
                    (0..3).filter_map(move |y| {
                        (cell(x, y) != cell(2, 0)).then_some((cell(x, y), ground()))
                    })
                })
                .collect(),
        )
        .unwrap();
        let mut path = VecDeque::from([
            cell(0, 1),
            cell(0, 2),
            cell(1, 2),
            cell(2, 2),
            cell(3, 2),
            cell(4, 2),
            cell(4, 1),
            cell(4, 0),
        ]);
        let profile = SearchProfile {
            surfaces: 1,
            corner_mode: engine_schema::CornerMode::Strict,
            speed_by_land: &[1; 9],
            nav_clearance: 1,
        };
        let occupied = |point| point == cell(2, 1);
        let work = smooth_path(&map, cell(0, 0), &profile, occupied, |_, _| true, &mut path);
        assert!(work > 0);
        assert!(path.len() < 8);
        assert_eq!(path.back(), Some(&cell(4, 0)));
        let mut from = cell(0, 0);
        for &to in &path {
            assert!(straight::trace(
                straight::center(from),
                straight::center(to),
                &mut 100,
                |a, b| straight::open_cross_configured(
                    &map,
                    a,
                    b,
                    1,
                    &[1; 9],
                    (1, engine_schema::CornerMode::Strict),
                    occupied
                )
            ));
            from = to;
        }
    }

    #[test]
    fn long_monotone_segment_is_not_limited_to_a_fixed_window() {
        let map =
            StaticMap::from_cells((0..512).map(|x| (cell(x, 0), ground())).collect()).unwrap();
        let mut path: VecDeque<_> = (1..512).map(|x| cell(x, 0)).collect();
        let profile = SearchProfile {
            surfaces: 1,
            nav_clearance: 1,
            corner_mode: engine_schema::CornerMode::Strict,
            speed_by_land: &[1; 9],
        };
        let work = smooth_path(
            &map,
            cell(0, 0),
            &profile,
            |_| false,
            |_, _| true,
            &mut path,
        );
        assert!(work < SMOOTH_LIMIT);
        assert_eq!(path, VecDeque::from([cell(511, 0)]));
    }

    #[test]
    fn exhaustion_retains_every_unprocessed_step() {
        let map =
            StaticMap::from_cells((0..512).map(|x| (cell(x, 0), ground())).collect()).unwrap();
        let mut path = VecDeque::new();
        for _ in 0..6 {
            path.extend((1..512).map(|x| cell(x, 0)));
            path.extend((0..511).rev().map(|x| cell(x, 0)));
        }
        let original = path.clone();
        let profile = SearchProfile {
            surfaces: 1,
            corner_mode: engine_schema::CornerMode::Strict,
            speed_by_land: &[1; 9],
            nav_clearance: 1,
        };
        assert_eq!(
            smooth_path(
                &map,
                cell(0, 0),
                &profile,
                |_| false,
                |_, _| true,
                &mut path
            ),
            SMOOTH_LIMIT
        );
        assert_eq!(path, original);
    }

    #[test]
    fn right_angle_turn_rewrites_to_a_diagonal() {
        let map = StaticMap::from_cells(
            (0..2)
                .flat_map(|y| (0..2).map(move |x| (cell(x, y), ground())))
                .collect(),
        )
        .unwrap();
        let profile = SearchProfile {
            surfaces: 1,
            nav_clearance: 1,
            corner_mode: engine_schema::CornerMode::Strict,
            speed_by_land: &[1; 9],
        };
        let mut path = VecDeque::from([cell(1, 0), cell(1, 1)]);
        smooth_path(
            &map,
            cell(0, 0),
            &profile,
            |_| false,
            |_, _| true,
            &mut path,
        );
        assert_eq!(path, VecDeque::from([cell(1, 1)]));
    }
}
