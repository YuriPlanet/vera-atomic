// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Surface-zero graph backed by the original direct cell array.
use super::core::{Edge, Graph, Visit};
use super::{
    ChunkCorridor, HEADING_RING, HEADING_TURNS, SearchFailure, SearchProfile, clearance_ok,
    distance, heading,
};
use engine_map::{CellBounds, CellCoord, StaticMap};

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
    pub visits: &'a mut [Visit<CellCoord>],
    pub stamp: u32,
}

impl<W> Graph for FlatGraph<'_, W>
where
    W: FnMut(CellCoord, bool, &mut usize) -> Result<Option<(u64, u64)>, SearchFailure>,
{
    type State = CellCoord;
    fn stamp(&self) -> u32 {
        self.stamp
    }
    fn visit(&mut self, cell: CellCoord) -> &mut Visit<CellCoord> {
        &mut self.visits[self
            .bounds
            .index(cell)
            .expect("queued cell is in bounds")
            .as_usize()]
    }
    fn goal(&self, cell: CellCoord) -> bool {
        cell == self.target
    }
    fn heuristic(&self, cell: CellCoord) -> u64 {
        distance(cell, self.target, self.config)
    }
    fn expand(
        &mut self,
        cell: CellCoord,
        visit: Visit<CellCoord>,
        remaining: &mut usize,
        edges: &mut Vec<Edge<CellCoord>>,
    ) -> Result<(), SearchFailure> {
        let origin = visit.parent.unwrap_or(self.start);
        let direction = if cell == self.start {
            heading(self.start, self.target)
        } else {
            heading(origin, cell)
        };
        for turn in HEADING_TURNS {
            let (dx, dy) = HEADING_RING[(direction + turn) % HEADING_RING.len()];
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
            let step = if dx != 0 && dy != 0 {
                self.config.diagonal_step_cost
            } else {
                self.config.orthogonal_step_cost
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
                state: next,
                cost: u64::from(step)
                    .saturating_mul(u64::from(multiplier.max(1)))
                    .saturating_add(addition),
                via_link: false,
            });
        }
        Ok(())
    }
}
