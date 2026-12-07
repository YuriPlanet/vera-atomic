// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellBounds, CellCoord, StaticMap};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

mod smooth;
mod zones;

pub(crate) use smooth::smooth_path;
pub(crate) use zones::{
    ChunkCorridor, ComponentResult, ZoneCache, ZoneQueryError, ZoneRequest, ZoneWork,
};

pub(crate) const SEARCH_LIMIT: usize = 100_000;
pub(crate) const FORMATION_LIMIT: usize = 65_536;

pub(crate) const NEIGHBORS: [(i32, i32); 8] = [
    (1, 0),
    (0, 1),
    (-1, 0),
    (0, -1),
    (1, 1),
    (-1, 1),
    (-1, -1),
    (1, -1),
];

// Clockwise in map coordinates. Equal-cost successors keep discovery order:
// straight ahead, then equal turns to the left and right.
const HEADING_RING: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];
const HEADING_TURNS: [usize; 8] = [0, 7, 1, 6, 2, 5, 3, 4];

fn heading(from: CellCoord, to: CellCoord) -> usize {
    let dx = (i64::from(to.x) - i64::from(from.x)).signum() as i32;
    let dy = (i64::from(to.y) - i64::from(from.y)).signum() as i32;
    HEADING_RING
        .iter()
        .position(|&direction| direction == (dx, dy))
        .unwrap_or(0)
}

fn distance(a: CellCoord, b: CellCoord, config: &engine_schema::PathfindingDef) -> u64 {
    let x = (i64::from(a.x) - i64::from(b.x)).unsigned_abs();
    let y = (i64::from(a.y) - i64::from(b.y)).unsigned_abs();
    u64::from(config.diagonal_step_cost) * x.min(y)
        + u64::from(config.orthogonal_step_cost) * (x.max(y) - x.min(y))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SearchFailure {
    NoPath,
    Budget,
}

pub(crate) struct SearchProfile<'a> {
    pub surfaces: u8,
    pub corner_mode: engine_schema::CornerMode,
    pub speed_by_land: &'a [i64; 9],
}

#[derive(Clone, Copy, Default)]
struct Visit {
    stamp: u32,
    cost: u64,
    parent: Option<CellCoord>,
}

#[derive(Clone, Copy, Default)]
struct CostVisit {
    stamp: u32,
    value: Option<(u64, u64)>,
}

/// Per-request cache; stamps keep subsequent searches independent.
#[derive(Default)]
pub(crate) struct PathCostCache {
    entries: Vec<CostVisit>,
    stamp: u32,
}

impl PathCostCache {
    pub(crate) fn begin(&mut self, len: usize) {
        self.entries.resize(len, CostVisit::default());
        if self.stamp == u32::MAX {
            self.entries.fill(CostVisit::default());
            self.stamp = 0;
        }
        self.stamp += 1;
    }

    pub(crate) fn get(&self, index: usize) -> Option<Option<(u64, u64)>> {
        let entry = self.entries.get(index)?;
        (entry.stamp == self.stamp).then_some(entry.value)
    }

    pub(crate) fn insert(&mut self, index: usize, value: Option<(u64, u64)>) {
        self.entries[index] = CostVisit {
            stamp: self.stamp,
            value,
        };
    }
}

type OpenNode = Reverse<(u64, u64, u64, CellCoord, u64)>;

#[derive(Default)]
pub(crate) struct SearchWorkspace {
    open: BinaryHeap<OpenNode>,
    visits: Vec<Visit>,
    stamp: u32,
    pub(crate) cost_cache: PathCostCache,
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

    #[cfg(test)]
    pub(crate) fn find_path(
        &mut self,
        map: &StaticMap,
        (start, target): (CellCoord, CellCoord),
        profile: &SearchProfile<'_>,
        occupied: impl Fn(CellCoord) -> bool,
        remaining_pops: &mut usize,
        path: &mut VecDeque<CellCoord>,
    ) -> Result<(), SearchFailure> {
        self.find_weighted_path(
            map,
            (start, target),
            profile,
            |cell, _, _| Ok((!occupied(cell)).then_some((0, 0))),
            remaining_pops,
            path,
        )
    }

    #[cfg(test)]
    pub(crate) fn find_weighted_path(
        &mut self,
        map: &StaticMap,
        (start, target): (CellCoord, CellCoord),
        profile: &SearchProfile<'_>,
        weight: impl FnMut(CellCoord, bool, &mut usize) -> Result<Option<(u64, u64)>, SearchFailure>,
        remaining_pops: &mut usize,
        path: &mut VecDeque<CellCoord>,
    ) -> Result<(), SearchFailure> {
        self.find_weighted_path_in(
            map,
            (start, target, None),
            (profile, &engine_schema::PathfindingDef::default()),
            weight,
            remaining_pops,
            path,
        )
    }

    pub(crate) fn find_weighted_path_in(
        &mut self,
        map: &StaticMap,
        (start, target, corridor): (CellCoord, CellCoord, Option<&ChunkCorridor>),
        (profile, config): (&SearchProfile<'_>, &engine_schema::PathfindingDef),
        mut weight: impl FnMut(CellCoord, bool, &mut usize) -> Result<Option<(u64, u64)>, SearchFailure>,
        remaining_pops: &mut usize,
        path: &mut VecDeque<CellCoord>,
    ) -> Result<(), SearchFailure> {
        path.clear();
        let bounds = map.bounds().ok_or(SearchFailure::NoPath)?;
        let start_index = bounds.index(start).ok_or(SearchFailure::NoPath)?;
        if bounds.index(target).is_none()
            || corridor.is_some_and(|area| !area.contains(start) || !area.contains(target))
        {
            return Err(SearchFailure::NoPath);
        }
        if start != target && weight(target, false, remaining_pops)?.is_none() {
            return Err(SearchFailure::NoPath);
        }
        self.begin(bounds);
        self.visits[start_index.as_usize()] = Visit {
            stamp: self.stamp,
            cost: 0,
            parent: None,
        };
        let initial = distance(start, target, config);
        let mut sequence = 0_u64;
        self.open
            .push(Reverse((initial, initial, sequence, start, 0)));
        while !self.open.is_empty() {
            if *remaining_pops == 0 {
                return Err(SearchFailure::Budget);
            }
            *remaining_pops -= 1;
            let Reverse((_, _, _, cell, cost)) = self.open.pop().expect("nonempty heap");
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
            let origin = self.visits[index.as_usize()].parent.unwrap_or(start);
            let direction = if cell == start {
                heading(start, target)
            } else {
                heading(origin, cell)
            };
            for turn in HEADING_TURNS {
                let (dx, dy) = HEADING_RING[(direction + turn) % HEADING_RING.len()];
                let (Some(x), Some(y)) = (cell.x.checked_add(dx), cell.y.checked_add(dy)) else {
                    continue;
                };
                let next = CellCoord { x, y };
                if corridor.is_some_and(|area| !area.contains(next)) {
                    continue;
                }
                let passable = |point| {
                    map.cell(point).is_some_and(|terrain| {
                        profile
                            .speed_by_land
                            .get(terrain.land_type as usize)
                            .is_some_and(|speed| *speed > 0)
                    })
                };
                if !map.can_cross_surfaces_with_corner(
                    cell,
                    next,
                    profile.surfaces,
                    profile.corner_mode == engine_schema::CornerMode::Loose,
                ) || !passable(next)
                {
                    continue;
                }
                if dx != 0 && dy != 0 && profile.corner_mode != engine_schema::CornerMode::Loose {
                    let first = CellCoord { x, y: cell.y };
                    let second = CellCoord { x: cell.x, y };
                    if !passable(first)
                        || !passable(second)
                        || (profile.corner_mode == engine_schema::CornerMode::Strict
                            && (weight(first, true, remaining_pops)?.is_none()
                                || weight(second, true, remaining_pops)?.is_none()))
                    {
                        continue;
                    }
                }
                let Some((extra, penalty)) = weight(next, false, remaining_pops)? else {
                    continue;
                };
                let index = bounds.index(next).expect("crossable neighbor is in bounds");
                let visit = &mut self.visits[index.as_usize()];
                let cost = cost
                    .saturating_add(u64::from(if dx != 0 && dy != 0 {
                        config.diagonal_step_cost
                    } else {
                        config.orthogonal_step_cost
                    }))
                    .saturating_add(if next == target && !config.target_cell_cost {
                        0
                    } else {
                        extra
                    })
                    .saturating_add(if next == target && !config.target_cell_cost {
                        0
                    } else {
                        penalty
                    });
                if visit.stamp != self.stamp || cost < visit.cost {
                    *visit = Visit {
                        stamp: self.stamp,
                        cost,
                        parent: Some(cell),
                    };
                    let remaining = distance(next, target, config);
                    sequence += 1;
                    self.open.push(Reverse((
                        cost.saturating_add(remaining),
                        remaining,
                        sequence,
                        next,
                        cost,
                    )));
                }
            }
        }
        Err(SearchFailure::NoPath)
    }
}

/// Enumerates only cells inside the map in increasing (Manhattan radius, y, x) order.
pub(crate) fn formation_candidates(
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
            land_type: 0,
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
                (cell(0, 0), cell(1, 1)),
                &SearchProfile {
                    surfaces: 1,
                    corner_mode: engine_schema::CornerMode::Strict,
                    speed_by_land: &[1; 9]
                },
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
                (cell(0, 0), cell(1, 1)),
                &SearchProfile {
                    surfaces: 1,
                    corner_mode: engine_schema::CornerMode::Strict,
                    speed_by_land: &[1; 9],
                },
                |_| false,
                &mut budget,
                &mut path,
            )
            .unwrap();
        assert_eq!(path, VecDeque::from([cell(1, 1)]));
        assert_eq!(budget, 18);
    }

    #[test]
    fn diagonal_rejects_occupied_corners_and_respects_surface_speed() {
        let map = flat(2);
        let mut search = SearchWorkspace::default();
        let mut path = VecDeque::new();
        let mut budget = 100;
        search
            .find_path(
                &map,
                (cell(0, 0), cell(1, 1)),
                &SearchProfile {
                    surfaces: 1,
                    corner_mode: engine_schema::CornerMode::Strict,
                    speed_by_land: &[1; 9],
                },
                |point| point == cell(1, 0),
                &mut budget,
                &mut path,
            )
            .unwrap();
        assert_eq!(path, VecDeque::from([cell(0, 1), cell(1, 1)]));

        let mut budget = 100;
        assert_eq!(
            search.find_path(
                &map,
                (cell(0, 0), cell(1, 1)),
                &SearchProfile {
                    surfaces: 2,
                    corner_mode: engine_schema::CornerMode::Strict,
                    speed_by_land: &[1; 9]
                },
                |_| false,
                &mut budget,
                &mut path
            ),
            Err(SearchFailure::NoPath)
        );
        let mut budget = 100;
        assert_eq!(
            search.find_path(
                &map,
                (cell(0, 0), cell(1, 1)),
                &SearchProfile {
                    surfaces: 1,
                    corner_mode: engine_schema::CornerMode::Strict,
                    speed_by_land: &[0; 9]
                },
                |_| false,
                &mut budget,
                &mut path
            ),
            Err(SearchFailure::NoPath)
        );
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
            land_type: 0,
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
    #[test]
    fn target_cell_cost_is_added_only_when_enabled() {
        let map = flat(2);
        for (step, enabled, ini) in [
            (
                10_u32,
                false,
                "[Pathfinding]\nOrthogonalStepCost=10\nDiagonalStepCost=10\nTargetCellCost=false\n",
            ),
            (
                10,
                true,
                "[Pathfinding]\nOrthogonalStepCost=10\nDiagonalStepCost=10\nTargetCellCost=true\n",
            ),
            (
                1000,
                false,
                "[Pathfinding]\nOrthogonalStepCost=1000\nDiagonalStepCost=1000\nTargetCellCost=false\n",
            ),
            (
                1000,
                true,
                "[Pathfinding]\nOrthogonalStepCost=1000\nDiagonalStepCost=1000\nTargetCellCost=true\n",
            ),
        ] {
            let compiled = engine_schema::compile_ini("target-cost.ini", ini).unwrap();
            let config = &compiled.rules.pathfinding;
            let profile = SearchProfile {
                surfaces: 1,
                corner_mode: engine_schema::CornerMode::Strict,
                speed_by_land: &[1; 9],
            };
            let target = cell(1, 0);
            let mut search = SearchWorkspace::default();
            let mut budget = 100;
            search
                .find_weighted_path_in(
                    &map,
                    (cell(0, 0), target, None),
                    (&profile, config),
                    |point, _, _| {
                        Ok(Some(if point == target {
                            (7 * u64::from(step), 3 * u64::from(step))
                        } else {
                            (0, 0)
                        }))
                    },
                    &mut budget,
                    &mut VecDeque::new(),
                )
                .unwrap();
            let index = map.bounds().unwrap().index(target).unwrap().as_usize();
            assert_eq!(
                search.visits[index].cost,
                u64::from(step) * if enabled { 11 } else { 1 }
            );
        }
    }

    #[test]
    fn saturated_priority_retains_the_original_node_cost() {
        let map = flat(3);
        let compiled = engine_schema::compile_ini(
            "max-cost.ini",
            "[Pathfinding]\nOrthogonalStepCost=4294967295\nDiagonalStepCost=4294967295\n",
        )
        .unwrap();
        let config = &compiled.rules.pathfinding;
        let profile = SearchProfile {
            surfaces: 1,
            corner_mode: engine_schema::CornerMode::Strict,
            speed_by_land: &[1; 9],
        };
        let mut search = SearchWorkspace::default();
        let mut path = VecDeque::new();
        let mut budget = 1000;
        let extra = u64::from(u32::MAX) * u64::from(u32::MAX);
        search
            .find_weighted_path_in(
                &map,
                (cell(0, 0), cell(2, 0), None),
                (&profile, config),
                |_, _, _| Ok(Some((extra, 0))),
                &mut budget,
                &mut path,
            )
            .unwrap();
        assert_eq!(path.back(), Some(&cell(2, 0)));
        let first = path.clone();
        let mut budget = 1000;
        search
            .find_weighted_path_in(
                &map,
                (cell(0, 0), cell(2, 0), None),
                (&profile, config),
                |_, _, _| Ok(Some((extra, 0))),
                &mut budget,
                &mut path,
            )
            .unwrap();
        assert_eq!(path, first);
    }
}
