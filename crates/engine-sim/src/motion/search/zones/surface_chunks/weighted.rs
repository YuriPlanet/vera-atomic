// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Freeze existing surface components before optional read-only worker routing.
use super::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct ComponentKey {
    surface: SurfaceId,
    chunk: usize,
    label: u8,
}
impl ComponentKey {
    fn new(key: Key, label: u8) -> Self {
        Self {
            surface: key.surface,
            chunk: key.chunk,
            label,
        }
    }
}
#[derive(Clone, Copy)]
struct Edge {
    to: usize,
    distance: u64,
}
struct Component {
    key: ComponentKey,
    mask: u64,
    edges: Vec<Edge>,
}

/// Immutable, request-local view built only by the serial coordinator.
pub(crate) struct FrozenSurfaceGraph {
    bounds: CellBounds,
    columns: usize,
    components: Vec<Component>,
    component_index: Vec<(SurfaceId, usize, usize)>,
    start: usize,
    target: Option<usize>,
}

pub(crate) struct WeightedSurfaceRoute {
    pub(crate) components: Vec<ComponentKey>,
    bounds: CellBounds,
    columns: usize,
    allowed: Vec<(SurfaceId, usize)>,
}
impl WeightedSurfaceRoute {
    /// Includes a one-chunk halo on the same surface, as in the flat corridor.
    pub(crate) fn contains(&self, node: SurfaceNode) -> bool {
        if self.bounds.index(node.cell).is_none() {
            return false;
        }
        let x = (i64::from(node.cell.x) - i64::from(self.bounds.min().x)) as usize;
        let y = (i64::from(node.cell.y) - i64::from(self.bounds.min().y)) as usize;
        self.allowed
            .binary_search(&(
                node.surface,
                y / labels::SIDE * self.columns + x / labels::SIDE,
            ))
            .is_ok()
    }
}

fn slot(chunk: usize, label: u8) -> usize {
    chunk * labels::CELLS + usize::from(label - 1)
}
fn spend(remaining: &mut usize, amount: usize) -> Result<(), SearchFailure> {
    *remaining = remaining.checked_sub(amount).ok_or(SearchFailure::Budget)?;
    Ok(())
}
fn register(
    entry: &Entry,
    chunk: usize,
    label: u8,
    components: &mut Vec<Component>,
    lookup: &mut Vec<Option<usize>>,
    remaining: &mut usize,
) -> Result<usize, SearchFailure> {
    let needed = entry.chunks.len().saturating_mul(labels::CELLS);
    if needed > lookup.len() {
        spend(remaining, needed - lookup.len())?;
        lookup.resize(needed, None);
    }
    let slot = slot(chunk, label);
    if let Some(index) = lookup[slot] {
        return Ok(index);
    }
    spend(remaining, labels::CELLS)?;
    let mut mask = 0_u64;
    for (offset, &value) in entry.chunks[chunk].labels.iter().enumerate() {
        if value == label {
            mask |= 1_u64 << offset;
        }
    }
    let index = components.len();
    components.push(Component {
        key: ComponentKey::new(entry.chunks[chunk].key, label),
        mask,
        edges: Vec::new(),
    });
    lookup[slot] = Some(index);
    Ok(index)
}

impl SurfaceChunkCache {
    /// Freeze reachable B components and directed edges in the serial phase.
    /// Unknown due to exhausted budget is returned as Budget, never NoPath.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn freeze_weighted_graph(
        &mut self,
        map: &StaticMap,
        (start, target): (SurfaceNode, SurfaceNode),
        profile: &SearchProfile<'_>,
        enabled: impl Fn(SurfaceNode) -> bool,
        remaining: &mut usize,
        built_chunks: &mut usize,
    ) -> Result<Option<FrozenSurfaceGraph>, SearchFailure> {
        let bounds = map.bounds().ok_or(SearchFailure::NoPath)?;
        if !available(map, start, profile, &enabled) || !available(map, target, profile, &enabled) {
            return Ok(None);
        }
        let entry_index = self.entry(map, bounds, profile);
        let entry = &mut self.entries[entry_index];
        let (start_key, start_offset) = entry.locate(start).ok_or(SearchFailure::NoPath)?;
        let (target_key, target_offset) = entry.locate(target).ok_or(SearchFailure::NoPath)?;
        let first = entry.prepare(map, start_key, profile, &enabled, remaining, built_chunks)?;
        let first_label = entry.chunks[first].labels[start_offset];
        if first_label == 0 {
            return Ok(None);
        }
        let goal = entry.prepare(map, target_key, profile, &enabled, remaining, built_chunks)?;
        let goal_label = entry.chunks[goal].labels[target_offset];
        if goal_label == 0 {
            return Ok(None);
        }
        let mut components = Vec::new();
        let mut lookup = Vec::new();
        let start_index = register(
            entry,
            first,
            first_label,
            &mut components,
            &mut lookup,
            remaining,
        )?;
        let mut current = 0;
        let mut candidates = Vec::new();
        while current < components.len() {
            let component = components[current].key;
            let key = Key {
                surface: component.surface,
                chunk: component.chunk,
            };
            let mask = components[current].mask;
            let mut edges = Vec::new();
            for offset in 0..labels::CELLS {
                spend(remaining, 1)?;
                if mask & (1_u64 << offset) == 0 {
                    continue;
                }
                let from = point(bounds, entry.columns, key, offset);
                let directions = if profile.corner_mode == engine_schema::CornerMode::Strict {
                    &super::super::NEIGHBORS[..4]
                } else {
                    &super::super::NEIGHBORS[..]
                };
                candidates.clear();
                for &(dx, dy) in directions {
                    spend(remaining, 1)?;
                    let (Some(x), Some(y)) =
                        (from.cell.x.checked_add(dx), from.cell.y.checked_add(dy))
                    else {
                        continue;
                    };
                    let to = SurfaceNode {
                        cell: CellCoord { x, y },
                        ..from
                    };
                    let Some((next_key, offset)) = entry.locate(to) else {
                        continue;
                    };
                    if key != next_key && can_cross_surface(map, from, to, profile, &enabled) {
                        candidates.push((next_key, offset, 1_u64));
                    }
                }
                for link in map.surface_links(from) {
                    spend(remaining, 1)?;
                    if !available(map, link.to, profile, &enabled) {
                        continue;
                    }
                    if let Some((next_key, offset)) = entry.locate(link.to) {
                        let dx =
                            (i64::from(link.to.cell.x) - i64::from(from.cell.x)).unsigned_abs();
                        let dy =
                            (i64::from(link.to.cell.y) - i64::from(from.cell.y)).unsigned_abs();
                        candidates.push((next_key, offset, dx.max(dy).max(1)));
                    }
                }
                for (next_key, offset, distance) in candidates.drain(..) {
                    let next =
                        entry.prepare(map, next_key, profile, &enabled, remaining, built_chunks)?;
                    let label = entry.chunks[next].labels[offset];
                    if label == 0 {
                        continue;
                    }
                    let to = register(entry, next, label, &mut components, &mut lookup, remaining)?;
                    if to != current {
                        edges.push(Edge { to, distance });
                    }
                }
            }
            let sort_work = edges
                .len()
                .saturating_mul(edges.len().max(1).ilog2() as usize + 1);
            spend(remaining, sort_work)?;
            edges.sort_unstable_by_key(|edge| (components[edge.to].key, edge.distance));
            edges.dedup_by_key(|edge| components[edge.to].key);
            components[current].edges = edges;
            current += 1;
        }
        let target_index = lookup.get(slot(goal, goal_label)).copied().flatten();
        let mut component_index: Vec<_> = components
            .iter()
            .enumerate()
            .map(|(index, component)| (component.key.surface, component.key.chunk, index))
            .collect();
        let sort_work = component_index
            .len()
            .saturating_mul(component_index.len().max(1).ilog2() as usize + 1);
        spend(remaining, sort_work)?;
        component_index.sort_unstable();
        Ok(Some(FrozenSurfaceGraph {
            bounds,
            columns: entry.columns,
            components,
            component_index,
            start: start_index,
            target: target_index,
        }))
    }
}

#[derive(Clone, Copy)]
struct Visit {
    cost: u64,
    parent: Option<usize>,
}
impl FrozenSurfaceGraph {
    fn component_for(
        &self,
        node: SurfaceNode,
        remaining: &mut usize,
    ) -> Result<Option<ComponentKey>, SearchFailure> {
        if self.bounds.index(node.cell).is_none() {
            return Ok(None);
        }
        let x = (i64::from(node.cell.x) - i64::from(self.bounds.min().x)) as usize;
        let y = (i64::from(node.cell.y) - i64::from(self.bounds.min().y)) as usize;
        let chunk = y / labels::SIDE * self.columns + x / labels::SIDE;
        let offset = y % labels::SIDE * labels::SIDE + x % labels::SIDE;
        spend(
            remaining,
            self.component_index.len().max(1).ilog2() as usize + 1,
        )?;
        let first = self
            .component_index
            .partition_point(|&(surface, value, _)| (surface, value) < (node.surface, chunk));
        for &(surface, value, index) in &self.component_index[first..] {
            if (surface, value) != (node.surface, chunk) {
                break;
            }
            spend(remaining, 1)?;
            if self.components[index].mask & (1_u64 << offset) != 0 {
                return Ok(Some(self.components[index].key));
            }
        }
        Ok(None)
    }
    /// Only a blocked cross-component transition is evidence for detachment.
    pub(crate) fn blocked_edge(
        &self,
        from: SurfaceNode,
        to: SurfaceNode,
        remaining: &mut usize,
    ) -> Result<Option<(ComponentKey, ComponentKey)>, SearchFailure> {
        let (Some(from), Some(to)) = (
            self.component_for(from, remaining)?,
            self.component_for(to, remaining)?,
        ) else {
            return Ok(None);
        };
        Ok((from != to).then_some((from, to)))
    }

    /// Worker-only weighted traversal and detached-edge retry over immutable data.
    pub(crate) fn weighted_route(
        &self,
        orthogonal: u32,
        threat: impl Fn(SurfaceNode) -> u64,
        detached: Option<(ComponentKey, ComponentKey)>,
        remaining: &mut usize,
    ) -> Result<Option<WeightedSurfaceRoute>, SearchFailure> {
        let Some(target) = self.target else {
            return Ok(None);
        };
        spend(remaining, self.components.len().saturating_mul(2))?;
        let mut visits: Vec<Option<Visit>> = vec![None; self.components.len()];
        let mut weights: Vec<Option<u64>> = vec![None; self.components.len()];
        let mut open = BinaryHeap::new();
        let mut sequence = 0_u64;
        visits[self.start] = Some(Visit {
            cost: 0,
            parent: None,
        });
        open.push(Reverse((0_u64, sequence, self.start)));
        while let Some(Reverse((cost, _, current))) = open.pop() {
            spend(remaining, 1)?;
            if visits[current].is_none_or(|visit| visit.cost != cost) {
                continue;
            }
            if current == target {
                let mut components = Vec::new();
                let mut cursor = current;
                loop {
                    components.push(self.components[cursor].key);
                    let Some(parent) = visits[cursor].and_then(|visit| visit.parent) else {
                        break;
                    };
                    cursor = parent;
                }
                components.reverse();
                let rows = self.bounds.height().div_ceil(labels::SIDE);
                let mut allowed = Vec::new();
                for component in &components {
                    spend(remaining, 9)?;
                    let x = component.chunk % self.columns;
                    let y = component.chunk / self.columns;
                    for yy in y.saturating_sub(1)..=(y + 1).min(rows - 1) {
                        for xx in x.saturating_sub(1)..=(x + 1).min(self.columns - 1) {
                            allowed.push((component.surface, yy * self.columns + xx));
                        }
                    }
                }
                let sort_work = allowed
                    .len()
                    .saturating_mul(allowed.len().max(1).ilog2() as usize + 1);
                spend(remaining, sort_work)?;
                allowed.sort_unstable();
                allowed.dedup();
                return Ok(Some(WeightedSurfaceRoute {
                    components,
                    bounds: self.bounds,
                    columns: self.columns,
                    allowed,
                }));
            }
            for edge in &self.components[current].edges {
                spend(remaining, 1)?;
                if detached == Some((self.components[current].key, self.components[edge.to].key)) {
                    continue;
                }
                let value = if let Some(value) = weights[edge.to] {
                    value
                } else {
                    let component = &self.components[edge.to];
                    let mut sum = 0_u128;
                    let mut count = 0_u128;
                    let key = Key {
                        surface: component.key.surface,
                        chunk: component.key.chunk,
                    };
                    for offset in 0..labels::CELLS {
                        spend(remaining, 1)?;
                        if component.mask & (1_u64 << offset) != 0 {
                            sum = sum.saturating_add(u128::from(threat(point(
                                self.bounds,
                                self.columns,
                                key,
                                offset,
                            ))));
                            count += 1;
                        }
                    }
                    let value = sum
                        .saturating_mul(labels::SIDE as u128)
                        .saturating_mul(u128::from(orthogonal))
                        / count.max(1);
                    let value = u64::try_from(value).unwrap_or(u64::MAX);
                    weights[edge.to] = Some(value);
                    value
                };
                let next = cost
                    .saturating_add(u64::from(orthogonal).saturating_mul(edge.distance))
                    .saturating_add(value);
                if visits[edge.to].is_some_and(|visit| visit.cost <= next) {
                    continue;
                }
                visits[edge.to] = Some(Visit {
                    cost: next,
                    parent: Some(current),
                });
                sequence = sequence.saturating_add(1);
                open.push(Reverse((next, sequence, edge.to)));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
impl SurfaceChunkCache {
    #[allow(clippy::too_many_arguments)]
    fn weighted_route(
        &mut self,
        map: &StaticMap,
        endpoints: (SurfaceNode, SurfaceNode),
        profile: &SearchProfile<'_>,
        orthogonal: u32,
        enabled: impl Fn(SurfaceNode) -> bool,
        threat: impl Fn(SurfaceNode) -> u64,
        detached: Option<(ComponentKey, ComponentKey)>,
        remaining: &mut usize,
        built: &mut usize,
    ) -> Result<Option<WeightedSurfaceRoute>, SearchFailure> {
        let Some(graph) =
            self.freeze_weighted_graph(map, endpoints, profile, enabled, remaining, built)?
        else {
            return Ok(None);
        };
        graph.weighted_route(orthogonal, threat, detached, remaining)
    }
}

#[cfg(test)]
#[path = "weighted_tests.rs"]
mod tests;
