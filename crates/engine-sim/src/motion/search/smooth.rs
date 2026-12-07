// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, collision-checked shortcuts over a complete adjacent-cell path.

use super::SearchProfile;
use crate::movement::straight;
use engine_map::{CellCoord, StaticMap};
use std::collections::VecDeque;

const WINDOW: usize = 32;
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
    let mut read = 0;
    let mut write = 0;
    let mut anchor = start;
    while read < path.len() && remaining > 0 {
        let mut best = read;
        for (index, &candidate) in path
            .iter()
            .enumerate()
            .take(path.len().min(read + WINDOW))
            .skip(read + 1)
        {
            let clear = straight::trace(
                straight::center(anchor),
                straight::center(candidate),
                &mut remaining,
                |from, to| {
                    edge_ok(from, to)
                        && straight::open_cross(
                            map,
                            from,
                            to,
                            profile.surfaces,
                            profile.speed_by_land,
                            profile.nav_clearance,
                            &mut occupied,
                        )
                },
            );
            if clear {
                best = index;
            }
            if remaining == 0 {
                break;
            }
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
                |a, b| straight::open_cross(&map, a, b, 1, &[1; 9], 1, occupied)
            ));
            from = to;
        }
    }

    #[test]
    fn exhaustion_retains_every_unprocessed_step() {
        let map =
            StaticMap::from_cells((0..512).map(|x| (cell(x, 0), ground())).collect()).unwrap();
        let mut path: VecDeque<_> = (1..512).map(|x| cell(x, 0)).collect();
        let profile = SearchProfile {
            surfaces: 1,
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
        assert_eq!(path.back(), Some(&cell(511, 0)));
        let last_long = path
            .iter()
            .enumerate()
            .filter_map(|(i, point)| {
                let prev = if i == 0 { cell(0, 0) } else { path[i - 1] };
                (point.x - prev.x > 1).then_some(i)
            })
            .next_back()
            .unwrap();
        assert!(
            path.iter()
                .skip(last_long + 1)
                .zip(path.iter().skip(last_long + 2))
                .all(|(a, b)| b.x == a.x + 1)
        );
    }
}
