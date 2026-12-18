// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Layered navigation graph for the shared search executor.
use super::core::{self, DirectionalVisits, Edge, Graph, Visit};
use super::{HEADING_RING, HEADING_TURNS, NEIGHBORS, SearchFailure, SearchProfile, heading};
use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode};
use std::collections::VecDeque;

const UNKNOWN: u8 = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SurfacePathStep {
    pub(crate) node: SurfaceNode,
    pub(crate) via_link: bool,
}
impl SurfacePathStep {
    pub(crate) fn ground(cell: CellCoord) -> Self {
        Self {
            node: SurfaceNode {
                surface: SurfaceId(0),
                cell,
            },
            via_link: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct State {
    node: SurfaceNode,
    heading: u8,
}

#[derive(Default)]
pub(crate) struct SurfaceSearchWorkspace {
    open: core::Open<State>,
    edges: Vec<Edge<State>>,
    visits: Vec<Visit<State>>,
    direction_visits: DirectionalVisits<State>,
    stamp: u32,
    pops: usize,
    link_checks: usize,
}

fn cell_distance(from: CellCoord, to: CellCoord) -> u64 {
    let x = (i64::from(from.x) - i64::from(to.x)).unsigned_abs();
    let y = (i64::from(from.y) - i64::from(to.y)).unsigned_abs();
    x.max(y)
}

pub(crate) fn heading_index(from: CellCoord, to: CellCoord) -> Option<u8> {
    let dx = (i64::from(to.x) - i64::from(from.x)).signum() as i32;
    let dy = (i64::from(to.y) - i64::from(from.y)).signum() as i32;
    NEIGHBORS
        .iter()
        .position(|&v| v == (dx, dy))
        .map(|v| v as u8)
}

pub(crate) fn available(
    map: &StaticMap,
    node: SurfaceNode,
    profile: &SearchProfile<'_>,
    enabled: &impl Fn(SurfaceNode) -> bool,
) -> bool {
    enabled(node)
        && map.surface_cell(node).is_some_and(|terrain| {
            terrain.allows_surface(profile.surfaces)
                && profile
                    .speed_by_land
                    .get(terrain.land_type as usize)
                    .is_some_and(|speed| *speed > 0)
                && (profile.nav_clearance <= 1 || map.clearance(node) >= profile.nav_clearance)
        })
}

pub(crate) fn cardinal(
    map: &StaticMap,
    from: SurfaceNode,
    to: SurfaceNode,
    profile: &SearchProfile<'_>,
    enabled: &impl Fn(SurfaceNode) -> bool,
) -> bool {
    let dx = i64::from(to.cell.x) - i64::from(from.cell.x);
    let dy = i64::from(to.cell.y) - i64::from(from.cell.y);
    let (a, b) = match (dx, dy) {
        (1, 0) => (0, 2),
        (0, 1) => (1, 3),
        (-1, 0) => (2, 0),
        (0, -1) => (3, 1),
        _ => return false,
    };
    from.surface == to.surface
        && available(map, from, profile, enabled)
        && available(map, to, profile, enabled)
        && map
            .surface_cell(from)
            .is_some_and(|v| v.edges & (1 << a) != 0)
        && map
            .surface_cell(to)
            .is_some_and(|v| v.edges & (1 << b) != 0)
}

pub(crate) fn can_cross_surface(
    map: &StaticMap,
    from: SurfaceNode,
    to: SurfaceNode,
    profile: &SearchProfile<'_>,
    enabled: &impl Fn(SurfaceNode) -> bool,
) -> bool {
    if from.surface != to.surface {
        return false;
    }
    let dx = i64::from(to.cell.x) - i64::from(from.cell.x);
    let dy = i64::from(to.cell.y) - i64::from(from.cell.y);
    if dx.abs() == 1 && dy.abs() == 1 {
        if profile.corner_mode == engine_schema::CornerMode::Loose {
            let (Some(a), Some(b)) = (map.surface_cell(from), map.surface_cell(to)) else {
                return false;
            };
            let x = if dx > 0 { (0, 2) } else { (2, 0) };
            let y = if dy > 0 { (1, 3) } else { (3, 1) };
            return available(map, from, profile, enabled)
                && available(map, to, profile, enabled)
                && a.edges & (1 << x.0) != 0
                && b.edges & (1 << x.1) != 0
                && a.edges & (1 << y.0) != 0
                && b.edges & (1 << y.1) != 0;
        }
        let a = SurfaceNode {
            cell: CellCoord {
                x: to.cell.x,
                y: from.cell.y,
            },
            ..from
        };
        let b = SurfaceNode {
            cell: CellCoord {
                x: from.cell.x,
                y: to.cell.y,
            },
            ..from
        };
        cardinal(map, from, a, profile, enabled)
            && cardinal(map, a, to, profile, enabled)
            && cardinal(map, from, b, profile, enabled)
            && cardinal(map, b, to, profile, enabled)
    } else {
        cardinal(map, from, to, profile, enabled)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct LinkTravel {
    pub teleport: bool,
    pub timed: bool,
}

struct SurfaceGraph<'a, W, E> {
    map: &'a StaticMap,
    target: SurfaceNode,
    profile: &'a SearchProfile<'a>,
    config: &'a engine_schema::PathfindingDef,
    travel: LinkTravel,
    weight: W,
    edge_multiplier: Option<super::EdgeMultiplier<'a>>,
    blocked_edge: Option<super::BlockedEdge<'a>>,
    enabled: E,
    visits: &'a mut [Visit<State>],
    direction_visits: &'a mut DirectionalVisits<State>,
    stamp: u32,
    pops: &'a mut usize,
    link_checks: &'a mut usize,
}
impl<W, E> Graph for SurfaceGraph<'_, W, E>
where
    W: FnMut(SurfaceNode, bool, &mut usize) -> Result<Option<(u64, u64)>, SearchFailure>,
    E: Fn(SurfaceNode) -> bool,
{
    type State = State;
    fn popped(&mut self) {
        *self.pops += 1;
    }
    fn stamp(&self) -> u32 {
        self.stamp
    }
    fn visit(&mut self, state: State) -> &mut Visit<State> {
        let index = self
            .map
            .node_index(state.node)
            .expect("queued node exists")
            .as_usize();
        if self.config.turn_cost != 0 || !self.map.surface_links(state.node).is_empty() {
            self.direction_visits
                .visit(index, self.stamp, state.heading)
        } else {
            &mut self.visits[index]
        }
    }
    fn goal(&self, state: State) -> bool {
        state.node == self.target
    }
    fn heuristic(&self, state: State) -> u64 {
        if state.node.surface == self.target.surface && !self.map.has_diagonal_links() {
            return super::distance(state.node.cell, self.target.cell, self.config);
        }
        // A diagonal authored link can advance both axes for the base cost.
        cell_distance(state.node.cell, self.target.cell).saturating_mul(u64::from(
            self.config
                .orthogonal_step_cost
                .min(self.config.diagonal_step_cost),
        ))
    }
    fn expand(
        &mut self,
        current: State,
        _: Visit<State>,
        remaining: &mut usize,
        edges: &mut Vec<Edge<State>>,
    ) -> Result<(), SearchFailure> {
        let previous = (current.heading != UNKNOWN).then(|| {
            HEADING_RING
                .iter()
                .position(|&v| v == NEIGHBORS[usize::from(current.heading)])
                .expect("heading exists")
        });
        let direction = previous.unwrap_or_else(|| heading(current.node.cell, self.target.cell));
        for turn in HEADING_TURNS {
            let heading = (direction + turn) % HEADING_RING.len();
            let (dx, dy) = HEADING_RING[heading];
            let (Some(x), Some(y)) = (
                current.node.cell.x.checked_add(dx),
                current.node.cell.y.checked_add(dy),
            ) else {
                continue;
            };
            let next = SurfaceNode {
                cell: CellCoord { x, y },
                ..current.node
            };
            if !can_cross_surface(self.map, current.node, next, self.profile, &self.enabled) {
                continue;
            }
            if dx != 0 && dy != 0 && self.profile.corner_mode == engine_schema::CornerMode::Strict {
                let a = SurfaceNode {
                    cell: CellCoord {
                        x,
                        y: current.node.cell.y,
                    },
                    ..current.node
                };
                let b = SurfaceNode {
                    cell: CellCoord {
                        x: current.node.cell.x,
                        y,
                    },
                    ..current.node
                };
                if (self.weight)(a, true, remaining)?.is_none()
                    || (self.weight)(b, true, remaining)?.is_none()
                {
                    continue;
                }
            }
            let Some((extra, penalty)) = (self.weight)(next, false, remaining)? else {
                if let Some(blocked) = self.blocked_edge {
                    blocked(current.node, next, remaining)?;
                }
                continue;
            };
            let addition = if next == self.target && !self.config.target_cell_cost {
                0
            } else {
                extra.saturating_add(penalty)
            };
            let multiplier = if let Some(edge) = self.edge_multiplier {
                edge(current.node, next, remaining)?
            } else {
                1
            };
            if multiplier == 0 {
                continue;
            }
            edges.push(Edge {
                state: State {
                    node: next,
                    // Grid relocation clears heading in the teleport executor; links
                    // instead retain the authored link's own exit direction.
                    heading: if self.travel.teleport {
                        UNKNOWN
                    } else {
                        heading_index(current.node.cell, next.cell).expect("adjacent")
                    },
                },
                cost: super::grid_step_cost(self.config, previous, heading, multiplier)
                    .saturating_add(addition),
                direction_bias: super::direction_bias(heading),
                via_link: false,
            });
        }
        for link in self.map.surface_links(current.node) {
            *remaining = remaining.checked_sub(1).ok_or(SearchFailure::Budget)?;
            *self.link_checks += 1;
            if (!self.travel.timed && link.transit_ticks != 0)
                || (current.heading == UNKNOWN && link.entry_mask != u8::MAX)
                || (current.heading != UNKNOWN && link.entry_mask & (1 << current.heading) == 0)
                || !available(self.map, link.to, self.profile, &self.enabled)
            {
                continue;
            }
            if let Some(edge) = self.edge_multiplier
                && edge(current.node, link.to, remaining)? == 0
            {
                continue;
            }
            let Some((extra, penalty)) = (self.weight)(link.to, false, remaining)? else {
                if let Some(blocked) = self.blocked_edge {
                    blocked(current.node, link.to, remaining)?;
                }
                continue;
            };
            let addition = if link.to == self.target && !self.config.target_cell_cost {
                0
            } else {
                extra.saturating_add(penalty)
            };
            edges.push(Edge {
                state: State {
                    node: link.to,
                    heading: heading_index(current.node.cell, link.to.cell)
                        .unwrap_or(current.heading),
                },
                cost: u64::from(self.config.orthogonal_step_cost)
                    .saturating_mul(cell_distance(current.node.cell, link.to.cell).max(1))
                    .saturating_add(addition),
                direction_bias: 0,
                via_link: true,
            });
        }
        Ok(())
    }
}

impl SurfaceSearchWorkspace {
    pub(crate) fn pops(&self) -> usize {
        self.pops
    }
    pub(crate) fn link_checks(&self) -> usize {
        self.link_checks
    }
    #[cfg(test)]
    pub(crate) fn find_surface_path(
        &mut self,
        map: &StaticMap,
        ((start, target, initial_heading), teleport): (
            (SurfaceNode, SurfaceNode, Option<u8>),
            bool,
        ),
        (profile, config): (&SearchProfile<'_>, &engine_schema::PathfindingDef),
        (enabled, weight): (
            impl Fn(SurfaceNode) -> bool,
            impl FnMut(SurfaceNode, bool, &mut usize) -> Result<Option<(u64, u64)>, SearchFailure>,
        ),
        remaining: &mut usize,
        path: &mut VecDeque<SurfacePathStep>,
    ) -> Result<(), SearchFailure> {
        self.find_surface_path_with_edges(
            map,
            (
                (start, target, initial_heading),
                LinkTravel {
                    teleport,
                    timed: true,
                },
            ),
            (profile, config),
            (enabled, weight, None),
            remaining,
            path,
        )
    }

    pub(crate) fn find_surface_path_with_edges(
        &mut self,
        map: &StaticMap,
        ((start, target, initial_heading), travel): (
            (SurfaceNode, SurfaceNode, Option<u8>),
            LinkTravel,
        ),
        (profile, config): (&SearchProfile<'_>, &engine_schema::PathfindingDef),
        (enabled, weight, edge_multiplier): (
            impl Fn(SurfaceNode) -> bool,
            impl FnMut(SurfaceNode, bool, &mut usize) -> Result<Option<(u64, u64)>, SearchFailure>,
            Option<super::EdgeMultiplier<'_>>,
        ),
        remaining: &mut usize,
        path: &mut VecDeque<SurfacePathStep>,
    ) -> Result<(), SearchFailure> {
        self.find_surface_path_with_hooks(
            map,
            ((start, target, initial_heading), travel),
            (profile, config),
            (enabled, weight, edge_multiplier, None),
            remaining,
            path,
        )
    }

    pub(crate) fn find_surface_path_with_hooks(
        &mut self,
        map: &StaticMap,
        ((start, target, initial_heading), travel): (
            (SurfaceNode, SurfaceNode, Option<u8>),
            LinkTravel,
        ),
        (profile, config): (&SearchProfile<'_>, &engine_schema::PathfindingDef),
        (enabled, mut weight, edge_multiplier, blocked_edge): (
            impl Fn(SurfaceNode) -> bool,
            impl FnMut(SurfaceNode, bool, &mut usize) -> Result<Option<(u64, u64)>, SearchFailure>,
            Option<super::EdgeMultiplier<'_>>,
            Option<super::BlockedEdge<'_>>,
        ),
        remaining: &mut usize,
        path: &mut VecDeque<SurfacePathStep>,
    ) -> Result<(), SearchFailure> {
        path.clear();
        self.pops = 0;
        self.link_checks = 0;
        if initial_heading.is_some_and(|v| v >= UNKNOWN)
            || !available(map, start, profile, &enabled)
            || !available(map, target, profile, &enabled)
        {
            return Err(SearchFailure::NoPath);
        }
        if start != target && weight(target, false, remaining)?.is_none() {
            return Err(SearchFailure::NoPath);
        }
        self.open.clear();
        let reset = self.stamp == u32::MAX;
        self.direction_visits.begin(map.node_slots(), reset);
        if config.turn_cost == 0 {
            self.visits.resize(map.node_slots(), Visit::default());
        }
        if reset {
            self.visits.fill(Visit::default());
            self.stamp = 0;
        }
        self.stamp += 1;
        let mut graph = SurfaceGraph {
            map,
            target,
            profile,
            config,
            travel,
            weight,
            edge_multiplier,
            blocked_edge,
            enabled,
            visits: &mut self.visits,
            direction_visits: &mut self.direction_visits,
            stamp: self.stamp,
            pops: &mut self.pops,
            link_checks: &mut self.link_checks,
        };
        core::run(
            &mut graph,
            &mut self.open,
            &mut self.edges,
            State {
                node: start,
                heading: initial_heading.unwrap_or(UNKNOWN),
            },
            remaining,
            |state, via_link| {
                path.push_front(SurfacePathStep {
                    node: state.node,
                    via_link,
                })
            },
        )
    }
}

#[cfg(test)]
#[path = "surface_tests.rs"]
mod tests;
