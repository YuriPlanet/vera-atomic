// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellBounds, CellCoord, StaticMap};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

pub(super) const SEARCH_LIMIT: usize = 100_000;
pub(super) const FORMATION_LIMIT: usize = 65_536;

pub(super) const NEIGHBORS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

fn distance(a: CellCoord, b: CellCoord) -> u64 {
    (i64::from(a.x) - i64::from(b.x)).unsigned_abs()
        + (i64::from(a.y) - i64::from(b.y)).unsigned_abs()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SearchFailure {
    NoPath,
    Budget,
}

#[derive(Clone, Copy, Default)]
struct Visit {
    stamp: u32,
    cost: u64,
    parent: Option<CellCoord>,
}

#[derive(Default)]
pub(super) struct SearchWorkspace {
    open: BinaryHeap<Reverse<(u64, u64, CellCoord)>>,
    visits: Vec<Visit>,
    stamp: u32,
}

impl SearchWorkspace {
    fn begin(&mut self, bounds: CellBounds) {
        self.open.clear();
        self.visits.resize(bounds.len(), Visit::default());
        if self.stamp == u32::MAX {
            self.visits.fill(Visit::default());
            self.stamp = 0;
        }
        self.stamp += 1;
    }

    pub(super) fn find_path(
        &mut self,
        map: &StaticMap,
        start: CellCoord,
        target: CellCoord,
        occupied: impl Fn(CellCoord) -> bool,
        remaining_pops: &mut usize,
        path: &mut VecDeque<CellCoord>,
    ) -> Result<(), SearchFailure> {
        path.clear();
        let bounds = map.bounds().ok_or(SearchFailure::NoPath)?;
        if start != target && occupied(target) {
            return Err(SearchFailure::NoPath);
        }
        let start_index = bounds.index(start).ok_or(SearchFailure::NoPath)?;
        if bounds.index(target).is_none() {
            return Err(SearchFailure::NoPath);
        }
        self.begin(bounds);
        self.visits[start_index.as_usize()] = Visit {
            stamp: self.stamp,
            cost: 0,
            parent: None,
        };
        let initial = distance(start, target);
        self.open.push(Reverse((initial, initial, start)));
        while !self.open.is_empty() {
            if *remaining_pops == 0 {
                return Err(SearchFailure::Budget);
            }
            *remaining_pops -= 1;
            let Reverse((total, remaining, cell)) = self.open.pop().expect("nonempty heap");
            let cost = total - remaining;
            let index = bounds.index(cell).expect("queued cell is in bounds");
            if self.visits[index.as_usize()].cost != cost {
                continue;
            }
            if cell == target {
                let mut cursor = target;
                while cursor != start {
                    path.push_front(cursor);
                    let index = bounds.index(cursor).expect("path is in bounds");
                    cursor = self.visits[index.as_usize()]
                        .parent
                        .expect("visited noninitial cell has a parent");
                }
                return Ok(());
            }
            for (dx, dy) in NEIGHBORS {
                let (Some(x), Some(y)) = (cell.x.checked_add(dx), cell.y.checked_add(dy)) else {
                    continue;
                };
                let next = CellCoord { x, y };
                if !map.can_cross(cell, next) || occupied(next) {
                    continue;
                }
                let index = bounds.index(next).expect("crossable neighbor is in bounds");
                let visit = &mut self.visits[index.as_usize()];
                let cost = cost + 1;
                if visit.stamp != self.stamp || cost < visit.cost {
                    *visit = Visit {
                        stamp: self.stamp,
                        cost,
                        parent: Some(cell),
                    };
                    let remaining = distance(next, target);
                    self.open.push(Reverse((cost + remaining, remaining, next)));
                }
            }
        }
        Err(SearchFailure::NoPath)
    }
}

/// Enumerates only cells inside the map in increasing (Manhattan radius, y, x) order.
pub(super) fn formation_candidates(
    bounds: CellBounds,
    target: CellCoord,
    mut visit: impl FnMut(CellCoord) -> bool,
) {
    let min = bounds.min();
    let (x0, y0) = (i64::from(min.x), i64::from(min.y));
    let (x1, y1) = (
        x0 + bounds.width() as i64 - 1,
        y0 + bounds.height() as i64 - 1,
    );
    let (tx, ty) = (i64::from(target.x), i64::from(target.y));
    let max_dx = (tx - x0).abs().max((tx - x1).abs());
    let limit = max_dx + (ty - y0).abs().max((ty - y1).abs());
    for radius in 0..=limit {
        let low = y0.max(ty - radius);
        let high = y1.min(ty + radius);
        let gap = radius - max_dx;
        let (first, second) = if gap <= 0 {
            (low..=high, None)
        } else {
            (low..=high.min(ty - gap), Some(low.max(ty + gap)..=high))
        };
        for y in first.chain(second.into_iter().flatten()) {
            let dx = radius - (y - ty).abs();
            let left = tx - dx;
            if (x0..=x1).contains(&left)
                && !visit(CellCoord {
                    x: left as i32,
                    y: y as i32,
                })
            {
                return;
            }
            let right = tx + dx;
            if dx != 0
                && (x0..=x1).contains(&right)
                && !visit(CellCoord {
                    x: right as i32,
                    y: y as i32,
                })
            {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::TerrainCell;

    fn cell(x: i32, y: i32) -> CellCoord {
        CellCoord { x, y }
    }

    fn flat(radius: i32) -> StaticMap {
        let ground = TerrainCell {
            height: 0,
            blocked: false,
            edges: 15,
        };
        StaticMap::from_cells(
            (-radius..=radius)
                .flat_map(|y| (-radius..=radius).map(move |x| (cell(x, y), ground)))
                .collect(),
        )
        .unwrap()
    }

    #[test]
    fn heap_pop_budget_and_stamp_rollover_keep_the_stable_tie() {
        let map = flat(2);
        let mut search = SearchWorkspace::default();
        let mut path = VecDeque::new();
        let mut budget = 1;
        assert_eq!(
            search.find_path(
                &map,
                cell(0, 0),
                cell(1, 1),
                |_| false,
                &mut budget,
                &mut path
            ),
            Err(SearchFailure::Budget)
        );
        assert_eq!(budget, 0);
        assert!(path.is_empty());
        search.stamp = u32::MAX;
        let mut budget = 20;
        search
            .find_path(
                &map,
                cell(0, 0),
                cell(1, 1),
                |_| false,
                &mut budget,
                &mut path,
            )
            .unwrap();
        assert_eq!(path, VecDeque::from([cell(0, 1), cell(1, 1)]));
        assert_eq!(budget, 17);
    }

    #[test]
    fn local_candidate_prefix_is_independent_of_map_size() {
        let near = |radius| {
            let mut visited = Vec::new();
            formation_candidates(flat(radius).bounds().unwrap(), cell(0, 0), |point| {
                visited.push(point);
                visited.len() < 5
            });
            visited
        };
        assert_eq!(
            near(2),
            [cell(0, 0), cell(0, -1), cell(-1, 0), cell(1, 0), cell(0, 1)]
        );
        assert_eq!(near(2), near(200));
    }

    #[test]
    fn searches_a_thin_map_in_single_cell_rings_to_the_far_edge() {
        let ground = TerrainCell {
            height: 0,
            blocked: false,
            edges: 15,
        };
        let map = StaticMap::from_cells((0..512).map(|y| (cell(-1, y), ground)).collect()).unwrap();
        let mut next = 0;
        formation_candidates(map.bounds().unwrap(), cell(-1, 0), |candidate| {
            assert_eq!(candidate, cell(-1, next));
            next += 1;
            next < 512
        });
        assert_eq!(next, 512);
    }
}
