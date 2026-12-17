// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse sector exits. Upper levels are optimistic: a cut inside a sector
//! is resolved by the child components, never used to reject a fine search.
use super::{SearchProfile, labels, mask};
use crate::search::surface::{available, can_cross_surface};
use engine_map::{CellCoord as Cell, StaticMap, SurfaceNode as Node};
use std::{cmp::Reverse, collections::BinaryHeap};

const SIDES: [i32; 3] = [8, 32, 128];
const SLOTS: usize = 4096;
const MAX_EXPAND: usize = 512;
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct ZoneStats {
    pub queries: [usize; 3],
    pub expanded: [usize; 3],
    pub rebuilt: [usize; 3],
    pub checks: [usize; 3],
    pub pruned: usize,
    pub widened: usize,
    pub exhausted: usize,
    pub uncertain: usize,
    pub legs: usize,
    pub reused: usize,
    pub inspected: usize,
    pub rerouted: usize,
    pub deferred: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Profile {
    surfaces: u8,
    lands: u16,
    clearance: u8,
    loose: bool,
    outside: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Region {
    origin: Node,
    level: usize,
}
impl Region {
    fn of(mut node: Node, level: usize) -> Self {
        let side = SIDES[level];
        node.cell.x = node.cell.x.div_euclid(side) * side;
        node.cell.y = node.cell.y.div_euclid(side) * side;
        Self {
            origin: node,
            level,
        }
    }
    fn slot(self) -> usize {
        let Cell { x, y } = self.origin.cell;
        let mut n = (x as u32).wrapping_mul(0x9e3779b1)
            ^ (y as u32).wrapping_mul(0x85ebca77)
            ^ u32::from(self.origin.surface.0).wrapping_mul(0x27d4eb2d)
            ^ (self.level as u32).wrapping_mul(0xc2b2ae35);
        n ^= n >> 16;
        n as usize % SLOTS
    }
    fn at(self, x: i32, y: i32) -> Node {
        Node {
            cell: Cell {
                x: self.origin.cell.x + x,
                y: self.origin.cell.y + y,
            },
            ..self.origin
        }
    }
}
fn offset(n: Node) -> usize {
    (n.cell.y.rem_euclid(8) * 8 + n.cell.x.rem_euclid(8)) as usize
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Gate {
    pub from: Node,
    pub to: Node,
}
struct Block {
    region: Region,
    profile: Profile,
    components: [u8; 64],
    exits: Vec<Gate>,
}
#[derive(Default)]
pub(crate) struct Hierarchy {
    // Only derived data. Identical work charges on hits and misses make
    // replacement order irrelevant for simulation and state hashing.
    cache: Vec<Option<Box<Block>>>,
}
impl Hierarchy {
    pub(super) fn invalidate(&mut self, node: Node) {
        if self.cache.is_empty() {
            return;
        }
        for level in 0..3 {
            for (dx, dy) in [(0, 0)].into_iter().chain(super::NEIGHBORS) {
                let Some((x, y)) = node.cell.x.checked_add(dx).zip(node.cell.y.checked_add(dy))
                else {
                    continue;
                };
                let region = Region::of(
                    Node {
                        cell: Cell { x, y },
                        ..node
                    },
                    level,
                );
                let slot = &mut self.cache[region.slot()];
                if slot.as_ref().is_some_and(|b| b.region == region) {
                    *slot = None;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn plan(
        &mut self,
        map: &StaticMap,
        start: Node,
        target: Node,
        profile: &SearchProfile<'_>,
        outside: bool,
        open: impl Fn(Node) -> bool,
        budget: &mut usize,
        stats: &mut ZoneStats,
    ) -> Option<Vec<Gate>> {
        if self.cache.is_empty() {
            self.cache.resize_with(SLOTS, || None);
        }
        let key = Profile {
            surfaces: profile.surfaces,
            lands: mask(profile),
            clearance: profile.nav_clearance,
            loose: profile.corner_mode == engine_schema::CornerMode::Loose,
            outside,
        };
        let mut q = Query {
            map,
            profile,
            key,
            open,
            cache: self,
            remaining: budget,
            stats,
            links: Vec::new(),
            charged: Vec::new(),
        };
        match q.refine(start, target) {
            Ok(Some(path)) => Some(path),
            Ok(None) => {
                q.stats.uncertain += 1;
                None
            }
            Err(()) => {
                q.stats.exhausted += 1;
                None
            }
        }
    }
}
struct Query<'a, F> {
    map: &'a StaticMap,
    profile: &'a SearchProfile<'a>,
    key: Profile,
    open: F,
    cache: &'a mut Hierarchy,
    remaining: &'a mut usize,
    stats: &'a mut ZoneStats,
    links: Vec<(Region, Node, Node)>,
    charged: Vec<Region>,
}
type Key = (Region, u8);
struct Visit {
    key: Key,
    entry: Gate,
    parent: usize,
}
impl<F: Fn(Node) -> bool> Query<'_, F> {
    fn charge(&mut self, l: usize, n: usize) -> Result<(), ()> {
        *self.remaining = self.remaining.checked_sub(n).ok_or(())?;
        self.stats.checks[l] += n;
        Ok(())
    }
    fn block(&mut self, region: Region) -> Result<&Block, ()> {
        let l = region.level;
        let side = SIDES[l];
        if let Err(i) = self.charged.binary_search(&region) {
            self.charge(
                l,
                side as usize * if self.key.loose && l == 0 { 12 } else { 4 }
                    + if l == 0 {
                        labels::BUILD_DIAGONAL_WORK
                    } else {
                        0
                    },
            )?;
            self.charged.insert(i, region);
        }
        let slot = &mut self.cache.cache[region.slot()];
        if slot
            .as_ref()
            .is_none_or(|b| b.region != region || b.profile != self.key)
        {
            let map = self.map;
            let enabled = &self.open;
            let cross = |a, b| can_cross_surface(map, a, b, self.profile, enabled);
            let node = |i: usize| region.at((i % 8) as i32, (i / 8) as i32);
            let components = if l == 0 {
                labels::build(
                    self.key.loose,
                    |i| available(map, node(i), self.profile, enabled),
                    |i, j| cross(node(i), node(j)),
                )
            } else {
                [1; 64]
            };
            let mut exits = Vec::new();
            for i in 0..side {
                // Visit gates from the middle out, retaining separate stretches.
                let k = if i % 2 == 0 {
                    side / 2 + i / 2
                } else {
                    side / 2 - 1 - i / 2
                };
                for (x, y, dx, dy) in [
                    (0, k, -1, 0),
                    (side - 1, k, 1, 0),
                    (k, 0, 0, -1),
                    (k, side - 1, 0, 1),
                ] {
                    let from = region.at(x, y);
                    let Some((x, y)) = from.cell.x.checked_add(dx).zip(from.cell.y.checked_add(dy))
                    else {
                        continue;
                    };
                    let to = Node {
                        cell: Cell { x, y },
                        ..from
                    };
                    if cross(from, to) {
                        exits.push(Gate { from, to });
                    }
                }
            }
            // A loose corner can be the sole connection across a diagonal
            // block boundary. Keep cardinal gates first for stable tie breaks.
            if l == 0 && self.key.loose {
                for (i, &component) in components.iter().enumerate() {
                    if component == 0 {
                        continue;
                    }
                    let from = node(i);
                    for &(dx, dy) in &super::NEIGHBORS[4..] {
                        let Some((x, y)) =
                            from.cell.x.checked_add(dx).zip(from.cell.y.checked_add(dy))
                        else {
                            continue;
                        };
                        let to = Node {
                            cell: Cell { x, y },
                            ..from
                        };
                        if Region::of(to, 0) != region && cross(from, to) {
                            exits.push(Gate { from, to });
                        }
                    }
                }
            }
            self.stats.rebuilt[l] += 1;
            *slot = Some(Box::new(Block {
                region,
                profile: self.key,
                components,
                exits,
            }));
        }
        Ok(slot.as_deref().unwrap())
    }
    fn key(&mut self, node: Node, l: usize) -> Result<Key, ()> {
        let region = Region::of(node, l);
        Ok((
            region,
            if l == 0 {
                self.block(region)?.components[offset(node)]
            } else {
                1
            },
        ))
    }
    fn refine(&mut self, start: Node, target: Node) -> Result<Option<Vec<Gate>>, ()> {
        let mut parent = Vec::new();
        for l in (0..3).rev() {
            self.links.clear();
            self.charge(l, self.map.links().len())?;
            for link in self.map.links() {
                if available(self.map, link.from, self.profile, &self.open)
                    && available(self.map, link.to, self.profile, &self.open)
                {
                    self.links
                        .push((Region::of(link.from, l), link.from, link.to));
                }
            }
            self.links.sort_unstable();
            let mut path = self.run(start, target, l, &parent)?;
            if path.is_none() && !parent.is_empty() {
                self.stats.widened += 1;
                path = self.run(start, target, l, &[])?;
            }
            if l == 0 {
                return Ok(path);
            }
            parent.clear();
            if let Some(steps) = path {
                // An optimistic parent cannot tell a bridge from its underpass.
                // Prune geographically. Actual traversal remains keyed by surface
                // and may switch layers only via a directed link.
                parent.push(Region::of(start, l).origin.cell);
                parent.extend(steps.iter().map(|s| Region::of(s.to, l).origin.cell));
                parent.sort_unstable();
                parent.dedup();
            }
        }
        Ok(None)
    }
    fn run(
        &mut self,
        start: Node,
        target: Node,
        l: usize,
        parents: &[Cell],
    ) -> Result<Option<Vec<Gate>>, ()> {
        self.stats.queries[l] += 1;
        let initial = self.key(start, l)?;
        let goal = self.key(target, l)?;
        if initial.1 == 0 || goal.1 == 0 {
            return Ok(None);
        }
        let mut queue = BinaryHeap::new();
        let mut visits = vec![Visit {
            key: initial,
            parent: usize::MAX,
            entry: Gate {
                from: start,
                to: start,
            },
        }];
        let mut seen = vec![(initial, 0usize)];
        queue.push(Reverse((0, Reverse(0), 0usize)));
        while let Some(Reverse((_, Reverse(distance), index))) = queue.pop() {
            let (r, component) = visits[index].key;
            self.stats.expanded[l] += 1;
            if (r, component) == goal {
                let mut route = Vec::new();
                let mut i = index;
                while i != 0 {
                    route.push(visits[i].entry);
                    i = visits[i].parent;
                }
                route.reverse();
                return Ok(Some(route));
            }
            if visits.len() >= MAX_EXPAND {
                return Err(());
            }
            let block = self.block(r)?;
            let labels = block.components;
            let mut edges = block.exits.clone();
            let first = self.links.partition_point(|k| k.0 < r);
            for &(_, from, to) in self.links[first..].iter().take_while(|k| k.0 == r) {
                edges.push(Gate { from, to });
            }
            self.charge(l, edges.len())?;
            // Deduplicate target blocks before charging their component build.
            let mut adjacent = Vec::new();
            let origin = visits[index].entry.to.cell;
            // Equal-cost exits to the same component retain their expansion order.
            // Prefer a crossing exactly on course. Otherwise keep the central gate,
            // rather than grazing a blocked corner or the far edge of a passage.
            let lateral = |point: Cell| {
                let delta = |a: i32, b: i32| i128::from(a) - i128::from(b);
                (delta(point.x, origin.x) * delta(target.cell.y, origin.y)
                    - delta(point.y, origin.y) * delta(target.cell.x, origin.x))
                .abs()
            };
            for edge in edges {
                if labels[offset(edge.from)] != component {
                    continue;
                }
                let next = Region::of(edge.to, l);
                if !parents.is_empty()
                    && parents
                        .binary_search(&Region::of(edge.to, l + 1).origin.cell)
                        .is_err()
                {
                    self.stats.pruned += 1;
                    continue;
                }
                let label = if l == 0 {
                    let idx = if let Some(i) = adjacent.iter().position(|(t, _)| *t == next) {
                        i
                    } else {
                        adjacent.push((next, self.block(next)?.components));
                        adjacent.len() - 1
                    };
                    adjacent[idx].1[offset(edge.to)]
                } else {
                    1
                };
                let key = (next, label);
                if label == 0 {
                    continue;
                }
                match seen.binary_search_by_key(&key, |&(k, _)| k) {
                    Ok(at) => {
                        let known = &mut visits[seen[at].1];
                        if l == 0
                            && known.parent == index
                            && lateral(edge.to.cell) == 0
                            && lateral(known.entry.to.cell) != 0
                        {
                            known.entry = edge;
                        }
                        continue;
                    }
                    Err(at) => seen.insert(at, (key, visits.len())),
                }
                let h = next
                    .origin
                    .cell
                    .x
                    .abs_diff(goal.0.origin.cell.x)
                    .saturating_add(next.origin.cell.y.abs_diff(goal.0.origin.cell.y))
                    / SIDES[l] as u32;
                let cost: u32 = distance + 1;
                queue.push(Reverse((
                    cost.saturating_add(h),
                    Reverse(cost),
                    visits.len(),
                )));
                visits.push(Visit {
                    key,
                    parent: index,
                    entry: edge,
                });
            }
        }
        Ok(None)
    }
}
