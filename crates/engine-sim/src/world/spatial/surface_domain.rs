// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded local continuity domain for contact-sourced ground areas.
use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode, TerrainCell, matching_edge};

use super::{SearchArea, spend};
use crate::core::passability::SurfacePassability;

const DIRECTIONS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

// Only allocate words reached by the budgeted search. A small contact
// stays local even at the far corner of a very large map.
#[derive(Default)]
struct Visited(Vec<(usize, u64)>);
impl Visited {
    fn contains(&self, index: usize) -> bool {
        self.0
            .binary_search_by_key(&(index / 64), |w| w.0)
            .is_ok_and(|i| self.0[i].1 & (1 << (index % 64)) != 0)
    }
    fn insert(&mut self, index: usize) {
        let word = index / 64;
        let bit = 1 << (index % 64);
        match self.0.binary_search_by_key(&word, |w| w.0) {
            Ok(i) => self.0[i].1 |= bit,
            Err(i) => self.0.insert(i, (word, bit)),
        }
    }
}
pub(crate) struct SurfaceDomain<'a> {
    map: &'a StaticMap,
    included: Visited,
}

impl SurfaceDomain<'_> {
    pub(crate) fn contains(&self, node: SurfaceNode) -> bool {
        self.map
            .node_index(node)
            .is_some_and(|index| self.included.contains(index.as_usize()))
    }
}

pub(crate) fn local_domain<'a>(
    map: &'a StaticMap,
    passability: &SurfacePassability,
    geometry: SearchArea,
    start: SurfaceNode,
    budget: &mut usize,
) -> Result<SurfaceDomain<'a>, ()> {
    let mut included = Visited::default();
    let Some(bounds) = map.bounds() else {
        return Ok(SurfaceDomain { map, included });
    };
    let Some((first, last)) = geometry.clipped_cells(bounds) else {
        return Ok(SurfaceDomain { map, included });
    };
    // A movement veto does not remove the physical point of impact.
    let start_enabled = passability.enabled(map, start) && map.surface_cell(start).is_some();
    if !start_enabled || !cell_in_bounds(start.cell, first, last) {
        return Ok(SurfaceDomain { map, included });
    }
    let Some(start_index) = map.node_index(start) else {
        return Ok(SurfaceDomain { map, included });
    };
    included.insert(start_index.as_usize());
    let mut queue = vec![start];
    let mut head = 0;
    while head < queue.len() {
        spend(budget)?;
        let current = queue[head];
        head += 1;
        let Some(current_terrain) = map.surface_cell(current) else {
            continue;
        };
        for (direction, (dx, dy)) in DIRECTIONS.into_iter().enumerate() {
            let next_cell = CellCoord {
                x: current.cell.x + dx,
                y: current.cell.y + dy,
            };
            if !cell_in_bounds(next_cell, first, last) || !geometry.cell_within_path(next_cell) {
                continue;
            }
            let base = map.cell(next_cell).map(|_| SurfaceNode {
                surface: SurfaceId(0),
                cell: next_cell,
            });
            for candidate in base.into_iter().chain(
                map.additional_surface_cells_at(next_cell)
                    .map(|cell| cell.node),
            ) {
                spend(budget)?;
                consider(
                    map,
                    passability,
                    current,
                    current_terrain,
                    candidate,
                    direction,
                    &mut included,
                    &mut queue,
                )?;
            }
        }
    }
    Ok(SurfaceDomain { map, included })
}

fn cell_in_bounds(cell: CellCoord, first: CellCoord, last: CellCoord) -> bool {
    (first.x..=last.x).contains(&cell.x) && (first.y..=last.y).contains(&cell.y)
}

#[allow(clippy::too_many_arguments)]
fn consider(
    map: &StaticMap,
    passability: &SurfacePassability,
    from: SurfaceNode,
    from_terrain: TerrainCell,
    to: SurfaceNode,
    direction: usize,
    included: &mut Visited,
    queue: &mut Vec<SurfaceNode>,
) -> Result<(), ()> {
    let Some(index) = map.node_index(to) else {
        return Ok(());
    };
    if included.contains(index.as_usize()) || !passability.enabled(map, to) {
        return Ok(());
    }
    let Some(to_terrain) = map.surface_cell(to) else {
        return Ok(());
    };
    if from_terrain.blocked || to_terrain.blocked {
        return Ok(());
    }
    let opposite = (direction + 2) % 4;
    if from_terrain.edges & (1 << direction) == 0
        || to_terrain.edges & (1 << opposite) == 0
        || !matching_edge(
            (from_terrain.height, from_terrain.ramp),
            (to_terrain.height, to_terrain.ramp),
            direction,
        )
    {
        return Ok(());
    }
    if from.surface != to.surface && !zero_link(map, from, to) && !zero_link(map, to, from) {
        return Ok(());
    }
    included.insert(index.as_usize());
    queue.push(to);
    Ok(())
}

fn zero_link(map: &StaticMap, from: SurfaceNode, to: SurfaceNode) -> bool {
    map.surface_links(from)
        .binary_search_by(|link| link.to.cmp(&to))
        .ok()
        .is_some_and(|index| map.surface_links(from)[index].transit_ticks == 0)
}
