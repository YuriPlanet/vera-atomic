// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellBounds, CellCoord, StaticMap};
use std::collections::VecDeque;

mod core;
mod flat;
mod smooth;
mod surface;
mod zones;
pub(crate) use zones::hierarchy;

use core::Visit;
pub(crate) use smooth::{SMOOTH_LIMIT, smooth_path};
pub(crate) use surface::{
    LinkTravel, SurfacePathStep, SurfaceSearchWorkspace, can_cross_surface, heading_index,
};
pub(crate) use zones::{
    ChunkCorridor, ComponentResult, FrozenSurfaceGraph, ZoneCache, ZoneQueryError, ZoneRequest,
    ZoneWork,
};

pub(crate) type EdgeMultiplier<'a> = &'a dyn Fn(
    engine_map::SurfaceNode,
    engine_map::SurfaceNode,
    &mut usize,
) -> Result<u32, SearchFailure>;

pub(crate) type BlockedEdge<'a> = &'a dyn Fn(
    engine_map::SurfaceNode,
    engine_map::SurfaceNode,
    &mut usize,
) -> Result<(), SearchFailure>;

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
    let scale = u64::from(config.orthogonal_step_cost);
    match config.heuristic {
        engine_schema::Heuristic::Euclidean => {
            let (x, y, scale) = (u128::from(x), u128::from(y), u128::from(scale));
            (x * x + y * y).saturating_mul(scale * scale).isqrt() as u64
        }
        engine_schema::Heuristic::Octile => {
            u64::from(config.diagonal_step_cost) * x.min(y) + scale * (x.max(y) - x.min(y))
        }
    }
}

fn grid_step_cost(
    config: &engine_schema::PathfindingDef,
    previous: Option<usize>,
    direction: usize,
    multiplier: u32,
) -> u64 {
    let diagonal = !direction.is_multiple_of(2);
    let step = if diagonal {
        config.diagonal_step_cost
    } else {
        config.orthogonal_step_cost
    };
    let turn = if previous.is_some_and(|previous| previous != direction) {
        u64::from(config.turn_cost)
    } else {
        0
    };
    (u64::from(step) * u64::from(multiplier)).saturating_add(turn)
}

fn direction_bias(direction: usize) -> u8 {
    // Rotate only the final tie key, independent of authored movement costs.
    [0, 4, 1, 5, 2, 6, 3, 7][direction]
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
    pub nav_clearance: u8,
}

impl SearchProfile<'_> {
    /// Air permission does not affect connectivity between terrain cells.
    fn contact_surfaces(&self) -> u8 {
        self.surfaces & engine_schema::SurfaceMask::CONTACT.0
    }
}

/// Surface-zero clearance check; the default needs no map lookup.
pub(crate) fn clearance_ok(map: &StaticMap, cell: CellCoord, required: u8) -> bool {
    required <= 1
        || map.clearance(engine_map::SurfaceNode {
            surface: engine_map::SurfaceId(0),
            cell,
        }) >= required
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

#[derive(Default)]
pub(crate) struct SearchWorkspace {
    open: core::Open<flat::State>,
    visits: Vec<Visit<flat::State>>,
    direction_visits: core::DirectionalVisits<flat::State>,
    edges: Vec<core::Edge<flat::State>>,
    stamp: u32,
    pub(crate) cost_cache: PathCostCache,
    pub(crate) surface: SurfaceSearchWorkspace,
}

impl SearchWorkspace {
    fn begin(&mut self, bounds: CellBounds, turn_cost: u32) {
        self.open.clear();
        let reset = self.stamp == u32::MAX;
        if reset {
            self.visits.fill(Visit::default());
            self.stamp = 0;
        }
        if turn_cost != 0 {
            self.direction_visits.begin(bounds.len(), reset);
        } else {
            self.visits.resize(bounds.len(), Visit::default());
            if reset {
                self.direction_visits.begin(0, true);
            }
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

    #[cfg(test)]
    pub(crate) fn find_weighted_path_in(
        &mut self,
        map: &StaticMap,
        (start, target, corridor): (CellCoord, CellCoord, Option<&ChunkCorridor>),
        (profile, config): (&SearchProfile<'_>, &engine_schema::PathfindingDef),
        weight: impl FnMut(CellCoord, bool, &mut usize) -> Result<Option<(u64, u64)>, SearchFailure>,
        remaining_pops: &mut usize,
        path: &mut VecDeque<CellCoord>,
    ) -> Result<(), SearchFailure> {
        self.find_weighted_path_with_edges(
            map,
            (start, target, corridor),
            (profile, config),
            (weight, None),
            remaining_pops,
            path,
        )
    }

    pub(crate) fn find_weighted_path_with_edges(
        &mut self,
        map: &StaticMap,
        (start, target, corridor): (CellCoord, CellCoord, Option<&ChunkCorridor>),
        (profile, config): (&SearchProfile<'_>, &engine_schema::PathfindingDef),
        (mut weight, edge_multiplier): (
            impl FnMut(CellCoord, bool, &mut usize) -> Result<Option<(u64, u64)>, SearchFailure>,
            Option<EdgeMultiplier<'_>>,
        ),
        remaining_pops: &mut usize,
        path: &mut VecDeque<CellCoord>,
    ) -> Result<(), SearchFailure> {
        path.clear();
        let bounds = map.bounds().ok_or(SearchFailure::NoPath)?;
        if bounds.index(start).is_none()
            || bounds.index(target).is_none()
            || corridor.is_some_and(|area| !area.contains(start) || !area.contains(target))
        {
            return Err(SearchFailure::NoPath);
        }
        if start != target && weight(target, false, remaining_pops)?.is_none() {
            return Err(SearchFailure::NoPath);
        }
        self.begin(bounds, config.turn_cost);
        let mut graph = flat::FlatGraph {
            map,
            bounds,
            start,
            target,
            corridor,
            profile,
            config,
            weight,
            edge_multiplier,
            visits: &mut self.visits,
            direction_visits: &mut self.direction_visits,
            stamp: self.stamp,
        };
        core::run(
            &mut graph,
            &mut self.open,
            &mut self.edges,
            (start, flat::UNKNOWN),
            remaining_pops,
            |(cell, _), _| path.push_front(cell),
        )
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
            ramp: 0,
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
                    speed_by_land: &[1; 9],
                    nav_clearance: 1,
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
                    nav_clearance: 1,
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
                    nav_clearance: 1,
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
                    speed_by_land: &[1; 9],
                    nav_clearance: 1,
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
                    speed_by_land: &[0; 9],
                    nav_clearance: 1,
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
            ramp: 0,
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
                nav_clearance: 1,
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
            nav_clearance: 1,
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

    #[test]
    fn expand_once_avoids_a_costly_cell_and_reuses_the_search_workspace() {
        let map = flat(3);
        for turn_cost in [0, 10] {
            let ini = format!("[Pathfinding]\nTurnCost={turn_cost}\n");
            let rules = engine_schema::compile_ini("expand-once.ini", &ini).unwrap();
            let profile = SearchProfile {
                surfaces: 1,
                nav_clearance: 1,
                corner_mode: engine_schema::CornerMode::Strict,
                speed_by_land: &[1; 9],
            };
            let mut search = SearchWorkspace::default();
            let mut first = None;
            for _ in 0..2 {
                let mut path = VecDeque::new();
                let mut budget = 1000;
                search
                    .find_weighted_path_in(
                        &map,
                        (cell(-2, 0), cell(2, 0), None),
                        (&profile, &rules.rules.pathfinding),
                        |point, _, _| Ok(Some((if point == cell(0, 0) { 100_000 } else { 0 }, 0))),
                        &mut budget,
                        &mut path,
                    )
                    .unwrap();
                assert_eq!(path.back(), Some(&cell(2, 0)));
                assert!(!path.contains(&cell(0, 0)));
                if let Some(previous) = &first {
                    assert_eq!(&path, previous);
                }
                first = Some(path);
            }
        }
    }
}
