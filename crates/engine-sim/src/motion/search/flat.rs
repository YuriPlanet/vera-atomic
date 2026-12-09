// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Surface-zero graph backed by the original direct cell array.
use super::core::{DirectionalVisits, Edge, Graph, Visit};
use super::{
    ChunkCorridor, HEADING_RING, HEADING_TURNS, SearchFailure, SearchProfile, clearance_ok,
    distance, heading,
};
use engine_map::{CellBounds, CellCoord, StaticMap};

pub(super) type State = (CellCoord, u8);
pub(super) const UNKNOWN: u8 = 8;

pub(super) struct FlatGraph<'a, W> {
    pub map: &'a StaticMap,
    pub bounds: CellBounds,
    pub start: CellCoord,
    pub target: CellCoord,
    pub corridor: Option<&'a ChunkCorridor>,
    pub profile: &'a SearchProfile<'a>,
    pub config: &'a engine_schema::PathfindingDef,
    pub weight: W,
    pub edge_multiplier: Option<super::EdgeMultiplier<'a>>,
    pub visits: &'a mut [Visit<State>],
    pub direction_visits: &'a mut DirectionalVisits<State>,
    pub stamp: u32,
}

impl<W> Graph for FlatGraph<'_, W>
where
    W: FnMut(CellCoord, bool, &mut usize) -> Result<Option<(u64, u64)>, SearchFailure>,
{
    type State = State;
    fn stamp(&self) -> u32 {
        self.stamp
    }
    fn search_closure(&self) -> engine_schema::SearchClosure {
        self.config.search_closure
    }
    fn visit(&mut self, (cell, direction): State) -> &mut Visit<State> {
        let index = self
            .bounds
            .index(cell)
            .expect("queued cell is in bounds")
            .as_usize();
        if self.config.turn_cost == 0 {
            &mut self.visits[index]
        } else {
            self.direction_visits.visit(index, self.stamp, direction)
        }
    }
    fn goal(&self, (cell, _): State) -> bool {
        cell == self.target
    }
    fn heuristic(&self, (cell, _): State) -> u64 {
        distance(cell, self.target, self.config)
    }
    fn expand(
        &mut self,
        (cell, arrival): State,
        _: Visit<State>,
        remaining: &mut usize,
        edges: &mut Vec<Edge<State>>,
    ) -> Result<(), SearchFailure> {
        let previous = (arrival != UNKNOWN).then_some(usize::from(arrival));
        let direction = previous.unwrap_or_else(|| heading(self.start, self.target));
        for turn in HEADING_TURNS {
            let heading = (direction + turn) % HEADING_RING.len();
            let (dx, dy) = HEADING_RING[heading];
            let (Some(x), Some(y)) = (cell.x.checked_add(dx), cell.y.checked_add(dy)) else {
                continue;
            };
            let next = CellCoord { x, y };
            if self.corridor.is_some_and(|area| !area.contains(next)) {
                continue;
            }
            let passable = |point| {
                clearance_ok(self.map, point, self.profile.nav_clearance)
                    && self.map.cell(point).is_some_and(|terrain| {
                        self.profile
                            .speed_by_land
                            .get(terrain.land_type as usize)
                            .is_some_and(|speed| *speed > 0)
                    })
            };
            if !self.map.can_cross_surfaces_with_corner(
                cell,
                next,
                self.profile.surfaces,
                self.profile.corner_mode == engine_schema::CornerMode::Loose,
            ) || !passable(next)
            {
                continue;
            }
            if dx != 0 && dy != 0 && self.profile.corner_mode != engine_schema::CornerMode::Loose {
                let first = CellCoord { x, y: cell.y };
                let second = CellCoord { x: cell.x, y };
                if !passable(first)
                    || !passable(second)
                    || (self.profile.corner_mode == engine_schema::CornerMode::Strict
                        && ((self.weight)(first, true, remaining)?.is_none()
                            || (self.weight)(second, true, remaining)?.is_none()))
                {
                    continue;
                }
            }
            let Some((extra, penalty)) = (self.weight)(next, false, remaining)? else {
                continue;
            };
            let addition = if next == self.target && !self.config.target_cell_cost {
                0
            } else {
                extra.saturating_add(penalty)
            };
            let multiplier = if let Some(edge) = self.edge_multiplier {
                edge(
                    engine_map::SurfaceNode {
                        surface: engine_map::SurfaceId(0),
                        cell,
                    },
                    engine_map::SurfaceNode {
                        surface: engine_map::SurfaceId(0),
                        cell: next,
                    },
                    remaining,
                )?
            } else {
                1
            };
            if multiplier == 0 {
                continue;
            }
            edges.push(Edge {
                state: (next, heading as u8),
                cost: super::grid_step_cost(self.config, previous, heading, multiplier)
                    .saturating_add(addition),
                direction_bias: super::direction_bias(self.config, heading),
                via_link: false,
            });
        }
        Ok(())
    }
}
