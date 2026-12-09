// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Rebuildable connectivity for immutable terrain and a ground passability mask.

use super::{NEIGHBORS, SearchFailure, SearchProfile};
use engine_map::{CellBounds, CellCoord, StaticMap};
mod chunks;
mod labels;
mod surface_chunks;
pub(crate) use chunks::{ChunkCorridor, ComponentResult, ZoneQueryError, ZoneRequest};
pub(crate) use surface_chunks::FrozenSurfaceGraph;

const CACHE_CAPACITY: usize = 8;
const PROJECTION_LIMIT: usize = 65_536;

#[derive(Default)]
pub(crate) struct ZoneWork {
    pub rejected: usize,
    pub built_cells: usize,
    pub projection_checks: usize,
}

struct Zones {
    surfaces: u8,
    mask: u16,
    nav_clearance: u8,
    loose: bool,
    labels: Vec<u32>,
}

#[derive(Default)]
pub(crate) struct ZoneCache {
    entries: Vec<Zones>,
    next: usize,
    queue: Vec<u32>,
    chunks: chunks::ChunkCache,
    surface_chunks: surface_chunks::SurfaceChunkCache,
}

fn coord(bounds: CellBounds, index: usize) -> CellCoord {
    CellCoord {
        x: (i64::from(bounds.min().x) + (index % bounds.width()) as i64) as i32,
        y: (i64::from(bounds.min().y) + (index / bounds.width()) as i64) as i32,
    }
}

fn mask(profile: &SearchProfile<'_>) -> u16 {
    let mut result = 0;
    for (land, speed) in profile.speed_by_land.iter().enumerate() {
        if *speed > 0 {
            result |= 1 << land;
        }
    }
    result
}

fn available(map: &StaticMap, cell: CellCoord, surfaces: u8, mask: u16, nav_clearance: u8) -> bool {
    super::clearance_ok(map, cell, nav_clearance)
        && map.cell(cell).is_some_and(|terrain| {
            terrain.allows_surface(surfaces) && mask & (1 << terrain.land_type) != 0
        })
}

fn can_cross_mask(
    map: &StaticMap,
    from: CellCoord,
    to: CellCoord,
    surfaces: u8,
    mask: u16,
    mode: engine_schema::CornerMode,
    nav_clearance: u8,
) -> bool {
    map.can_cross_surfaces_with_corner(from, to, surfaces, mode == engine_schema::CornerMode::Loose)
        && (from.x == to.x
            || from.y == to.y
            || mode == engine_schema::CornerMode::Loose
            || (available(
                map,
                CellCoord { x: from.x, y: to.y },
                surfaces,
                mask,
                nav_clearance,
            ) && available(
                map,
                CellCoord { x: to.x, y: from.y },
                surfaces,
                mask,
                nav_clearance,
            )))
}

fn build(
    map: &StaticMap,
    bounds: CellBounds,
    profile: &SearchProfile<'_>,
    mask: u16,
    queue: &mut Vec<u32>,
) -> Zones {
    let mut labels = vec![0; bounds.len()];
    let mut label = 0_u32;
    for index in 0..bounds.len() {
        let cell = coord(bounds, index);
        if labels[index] != 0
            || !available(map, cell, profile.surfaces, mask, profile.nav_clearance)
        {
            continue;
        }
        label += 1;
        labels[index] = label;
        queue.clear();
        queue.push(index as u32);
        let mut head = 0;
        while head < queue.len() {
            let cell = coord(bounds, queue[head] as usize);
            head += 1;
            // Every admitted diagonal also admits both two-edge cardinal paths
            // through passable side cells, so cardinal flood has the same
            // connected components without evaluating those diagonals again.
            let neighbors = if profile.corner_mode == engine_schema::CornerMode::Loose {
                &NEIGHBORS[..]
            } else {
                &NEIGHBORS[..4]
            };
            for (dx, dy) in neighbors.iter().copied() {
                let (Some(x), Some(y)) = (cell.x.checked_add(dx), cell.y.checked_add(dy)) else {
                    continue;
                };
                let next = CellCoord { x, y };
                let Some(next_index) = bounds.index(next) else {
                    continue;
                };
                let next_index = next_index.as_usize();
                if labels[next_index] != 0
                    || !available(map, next, profile.surfaces, mask, profile.nav_clearance)
                    || !can_cross_mask(
                        map,
                        cell,
                        next,
                        profile.surfaces,
                        mask,
                        profile.corner_mode,
                        profile.nav_clearance,
                    )
                {
                    continue;
                }
                labels[next_index] = label;
                queue.push(next_index as u32);
            }
        }
    }
    Zones {
        surfaces: profile.surfaces & 3,
        mask,
        nav_clearance: profile.nav_clearance,
        loose: profile.corner_mode == engine_schema::CornerMode::Loose,
        labels,
    }
}

impl ZoneCache {
    pub(crate) fn mark_surface_change(&mut self, node: engine_map::SurfaceNode) {
        self.surface_chunks.mark_dirty(node);
    }

    pub(crate) fn surface_reachable(
        &mut self,
        map: &StaticMap,
        (start, target): (engine_map::SurfaceNode, engine_map::SurfaceNode),
        profile: &SearchProfile<'_>,
        enabled: impl Fn(engine_map::SurfaceNode) -> bool,
        budget: &mut usize,
        built_chunks: &mut usize,
    ) -> Result<bool, SearchFailure> {
        self.surface_chunks
            .reachable(map, (start, target), profile, enabled, budget, built_chunks)
    }

    /// Freeze the optional weighted graph in the serial movement coordinator.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn freeze_weighted_surface_graph(
        &mut self,
        map: &StaticMap,
        endpoints: (engine_map::SurfaceNode, engine_map::SurfaceNode),
        profile: &SearchProfile<'_>,
        enabled: impl Fn(engine_map::SurfaceNode) -> bool,
        budget: &mut usize,
        built_chunks: &mut usize,
    ) -> Result<Option<FrozenSurfaceGraph>, SearchFailure> {
        self.surface_chunks.freeze_weighted_graph(
            map,
            endpoints,
            profile,
            enabled,
            budget,
            built_chunks,
        )
    }

    pub(crate) fn mark_structural_change(&mut self, cell: CellCoord) {
        self.chunks.mark_dirty(cell);
    }
    pub(crate) fn expire_structural_query(&mut self, frame: u64) {
        self.chunks.expire(frame);
    }

    /// Return a complete structural component. Contact-capable obstacles are
    /// tested per request by the supplied closure; budget failure is unknown.
    pub(crate) fn structural_component(
        &mut self,
        map: &StaticMap,
        request: ZoneRequest,
        profile: &SearchProfile<'_>,
        structural: impl Fn(CellCoord) -> bool,
        blocked: impl FnMut(CellCoord, &mut usize) -> Result<bool, SearchFailure>,
        budget: &mut usize,
    ) -> Result<ComponentResult<'_>, ZoneQueryError> {
        self.chunks
            .component(map, request, profile, structural, blocked, budget)
    }

    pub(crate) fn cold_build_cells(&self, map: &StaticMap, profile: &SearchProfile<'_>) -> usize {
        let key = mask(profile);
        if self.entries.iter().any(|entry| {
            entry.mask == key
                && entry.surfaces == profile.surfaces & 3
                && entry.nav_clearance == profile.nav_clearance
                && entry.loose == (profile.corner_mode == engine_schema::CornerMode::Loose)
        }) {
            0
        } else {
            map.bounds().map_or(0, |bounds| bounds.len())
        }
    }

    pub(crate) fn hash(&self, h: &mut crate::hash::Fnv) {
        h.u64(self.entries.len() as u64);
        for entry in &self.entries {
            h.u8(entry.surfaces);
            h.u32(u32::from(entry.mask));
            h.u8(entry.nav_clearance);
            h.u8(u8::from(entry.loose));
        }
        h.u64(self.next as u64);
        self.chunks.hash(h);
        self.surface_chunks.hash(h);
    }

    fn ensure(
        &mut self,
        map: &StaticMap,
        bounds: CellBounds,
        profile: &SearchProfile<'_>,
        work: &mut ZoneWork,
    ) -> usize {
        let key = mask(profile);
        if let Some(index) = self.entries.iter().position(|entry| {
            entry.mask == key
                && entry.surfaces == profile.surfaces & 3
                && entry.nav_clearance == profile.nav_clearance
                && entry.loose == (profile.corner_mode == engine_schema::CornerMode::Loose)
        }) {
            return index;
        }
        work.built_cells += bounds.len();
        let entry = build(map, bounds, profile, key, &mut self.queue);
        if self.entries.len() < CACHE_CAPACITY {
            self.entries.push(entry);
            self.entries.len() - 1
        } else {
            let index = self.next;
            self.entries[index] = entry;
            self.next = (self.next + 1) % CACHE_CAPACITY;
            index
        }
    }

    pub(crate) fn prewarm(&mut self, map: &StaticMap, profile: &SearchProfile<'_>) -> bool {
        if self.entries.len() >= CACHE_CAPACITY {
            return false;
        }
        if let Some(bounds) = map.bounds() {
            self.ensure(map, bounds, profile, &mut ZoneWork::default());
        }
        true
    }

    /// Prepare this profile and tell the caller whether projection needs its
    /// lazily assembled list of other units' projected destinations.
    pub(crate) fn needs_projection(
        &mut self,
        map: &StaticMap,
        start: CellCoord,
        requested: CellCoord,
        profile: &SearchProfile<'_>,
        work: &mut ZoneWork,
    ) -> bool {
        let Some(bounds) = map.bounds() else {
            return false;
        };
        let index = self.ensure(map, bounds, profile, work);
        let zones = &self.entries[index].labels;
        let zone_at = |cell| bounds.index(cell).map_or(0, |i| zones[i.as_usize()]);
        let source = zone_at(start);
        source != 0 && zone_at(requested) != source
    }

    /// Compare two cells using the cached static profile, charging cold builds.
    pub(crate) fn same_component(
        &mut self,
        map: &StaticMap,
        (start, target): (CellCoord, CellCoord),
        profile: &SearchProfile<'_>,
        work: &mut ZoneWork,
        remaining_cells: &mut usize,
    ) -> Result<bool, SearchFailure> {
        let bounds = map.bounds().ok_or(SearchFailure::NoPath)?;
        let cold = self.cold_build_cells(map, profile);
        *remaining_cells = remaining_cells
            .checked_sub(cold)
            .ok_or(SearchFailure::Budget)?;
        let index = self.ensure(map, bounds, profile, work);
        let labels = &self.entries[index].labels;
        let label = |cell| bounds.index(cell).map_or(0, |i| labels[i.as_usize()]);
        let source = label(start);
        Ok(source != 0 && source == label(target))
    }

    /// Find a statically reachable free cell in Manhattan, y, x order.
    #[cfg(test)]
    pub(crate) fn target(
        &mut self,
        map: &StaticMap,
        start: CellCoord,
        requested: CellCoord,
        profile: &SearchProfile<'_>,
        occupied: impl Fn(CellCoord) -> bool,
        work: &mut ZoneWork,
    ) -> Result<CellCoord, SearchFailure> {
        self.target_with_policy(map, (start, requested), profile, occupied, work, false)
    }

    pub(crate) fn target_with_policy(
        &mut self,
        map: &StaticMap,
        (start, requested): (CellCoord, CellCoord),
        profile: &SearchProfile<'_>,
        occupied: impl Fn(CellCoord) -> bool,
        work: &mut ZoneWork,
        adjacent_only: bool,
    ) -> Result<CellCoord, SearchFailure> {
        let bounds = map.bounds().ok_or(SearchFailure::NoPath)?;
        let index = self.ensure(map, bounds, profile, work);
        let zones = &self.entries[index].labels;
        let zone_at = |cell| bounds.index(cell).map_or(0, |i| zones[i.as_usize()]);
        let source_zone = zone_at(start);
        if source_zone == 0 {
            return Err(SearchFailure::NoPath);
        }
        if !adjacent_only && zone_at(requested) == source_zone {
            return Ok(requested);
        }
        work.rejected += 1;
        project(
            bounds,
            start,
            requested,
            |cell| zone_at(cell) == source_zone,
            occupied,
            work,
            adjacent_only,
        )
    }
}

fn project(
    bounds: CellBounds,
    start: CellCoord,
    requested: CellCoord,
    reachable: impl Fn(CellCoord) -> bool,
    occupied: impl Fn(CellCoord) -> bool,
    work: &mut ZoneWork,
    adjacent_only: bool,
) -> Result<CellCoord, SearchFailure> {
    let min = bounds.min();
    let (x0, y0) = (i64::from(min.x), i64::from(min.y));
    let (x1, y1) = (
        x0 + bounds.width() as i64 - 1,
        y0 + bounds.height() as i64 - 1,
    );
    let (tx, ty) = (i64::from(requested.x), i64::from(requested.y));
    if adjacent_only {
        let mut best = None;
        for (dx, dy) in NEIGHBORS {
            let (Some(x), Some(y)) = (requested.x.checked_add(dx), requested.y.checked_add(dy))
            else {
                continue;
            };
            let cell = CellCoord { x, y };
            if bounds.index(cell).is_none() {
                continue;
            }
            if work.projection_checks >= PROJECTION_LIMIT {
                return Err(SearchFailure::Budget);
            }
            work.projection_checks += 1;
            if !reachable(cell) || (cell != start && occupied(cell)) {
                continue;
            }
            let xdist = i128::from(x) - i128::from(start.x);
            let ydist = i128::from(y) - i128::from(start.y);
            let key = (xdist * xdist + ydist * ydist, y, x);
            if best.is_none_or(|(old, _)| key < old) {
                best = Some((key, cell));
            }
        }
        return best.map(|(_, cell)| cell).ok_or(SearchFailure::NoPath);
    }
    let min_dx = (tx - tx.clamp(x0, x1)).abs();
    let first = min_dx + (ty - ty.clamp(y0, y1)).abs();
    let max_dx = (tx - x0).abs().max((tx - x1).abs());
    let last = max_dx + (ty - y0).abs().max((ty - y1).abs());
    for radius in first..=last {
        let low = y0.max(ty - (radius - min_dx));
        let high = y1.min(ty + (radius - min_dx));
        let gap = radius - max_dx;
        let (first_rows, second_rows) = if gap <= 0 {
            (low..=high, None)
        } else {
            (low..=high.min(ty - gap), Some(low.max(ty + gap)..=high))
        };
        for y in first_rows.chain(second_rows.into_iter().flatten()) {
            let dx = radius - (y - ty).abs();
            for x in [tx - dx, tx + dx] {
                if x < x0 || x > x1 {
                    continue;
                }
                if work.projection_checks >= PROJECTION_LIMIT {
                    return Err(SearchFailure::Budget);
                }
                work.projection_checks += 1;
                let cell = CellCoord {
                    x: x as i32,
                    y: y as i32,
                };
                if reachable(cell) && (cell == start || !occupied(cell)) {
                    return Ok(cell);
                }
                if dx == 0 {
                    break;
                }
            }
        }
    }
    Err(SearchFailure::NoPath)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::TerrainCell;

    fn cell(x: i32, y: i32) -> CellCoord {
        CellCoord { x, y }
    }

    fn terrain(land_type: u8) -> TerrainCell {
        TerrainCell {
            ramp: 0,
            height: 0,
            blocked: false,
            edges: 15,
            land_type,
        }
    }

    #[test]
    fn profiles_distinguish_materials_and_projection_skips_occupied_cells() {
        let map = StaticMap::from_cells(vec![
            (cell(-2, 0), terrain(0)),
            (cell(-1, 0), terrain(0)),
            (cell(0, 0), terrain(2)),
            (cell(1, 0), terrain(0)),
        ])
        .unwrap();
        let mut speeds = [1; 9];
        speeds[2] = 0;
        let mut cache = ZoneCache::default();
        let mut work = ZoneWork::default();
        assert_eq!(
            cache.target(
                &map,
                cell(-2, 0),
                cell(1, 0),
                &SearchProfile {
                    surfaces: 1,
                    corner_mode: engine_schema::CornerMode::Strict,
                    speed_by_land: &speeds,
                    nav_clearance: 1,
                },
                |point| point == cell(-1, 0),
                &mut work
            ),
            Ok(cell(-2, 0))
        );
        assert_eq!(work.rejected, 1);
        assert_eq!(work.built_cells, 4);
        speeds[2] = 1;
        let mut work = ZoneWork::default();
        assert_eq!(
            cache.target(
                &map,
                cell(-2, 0),
                cell(1, 0),
                &SearchProfile {
                    surfaces: 1,
                    corner_mode: engine_schema::CornerMode::Strict,
                    speed_by_land: &speeds,
                    nav_clearance: 1,
                },
                |_| false,
                &mut work
            ),
            Ok(cell(1, 0))
        );
        assert_eq!(work.rejected, 0);
        assert_eq!(work.built_cells, 4);
        let mut work = ZoneWork::default();
        assert_eq!(
            cache.target(
                &map,
                cell(-2, 0),
                cell(1, 0),
                &SearchProfile {
                    surfaces: 1,
                    corner_mode: engine_schema::CornerMode::Strict,
                    speed_by_land: &speeds,
                    nav_clearance: 1,
                },
                |_| false,
                &mut work
            ),
            Ok(cell(1, 0))
        );
        assert_eq!(work.built_cells, 0);
    }

    #[test]
    fn extreme_out_of_bounds_target_projects_to_nearest_negative_cell() {
        let map = StaticMap::from_cells(
            (-2..=-1)
                .flat_map(|y| (-2..=-1).map(move |x| (cell(x, y), terrain(0))))
                .collect(),
        )
        .unwrap();
        let mut cache = ZoneCache::default();
        let mut work = ZoneWork::default();
        assert_eq!(
            cache.target(
                &map,
                cell(-2, -1),
                cell(i32::MAX, i32::MIN),
                &SearchProfile {
                    surfaces: 1,
                    corner_mode: engine_schema::CornerMode::Strict,
                    speed_by_land: &[1; 9],
                    nav_clearance: 1,
                },
                |_| false,
                &mut work
            ),
            Ok(cell(-1, -2))
        );
        assert_eq!(work.projection_checks, 1);
    }

    #[test]
    fn cache_eviction_rebuilds_exactly_the_same_labels() {
        let map = StaticMap::from_cells(vec![(cell(0, 0), terrain(0)), (cell(1, 0), terrain(0))])
            .unwrap();
        let mut cache = ZoneCache::default();
        for signature in 0..=CACHE_CAPACITY {
            let mut speeds = [0; 9];
            speeds[0] = 1;
            for (bit, speed) in speeds.iter_mut().skip(1).enumerate() {
                *speed = if signature & (1 << bit) != 0 { 1 } else { 0 };
            }
            let mut work = ZoneWork::default();
            assert_eq!(
                cache.target(
                    &map,
                    cell(0, 0),
                    cell(1, 0),
                    &SearchProfile {
                        surfaces: 1,
                        corner_mode: engine_schema::CornerMode::Strict,
                        speed_by_land: &speeds,
                        nav_clearance: 1,
                    },
                    |_| false,
                    &mut work
                ),
                Ok(cell(1, 0))
            );
        }
        assert_eq!(cache.entries.len(), CACHE_CAPACITY);
        let mut speeds = [0; 9];
        speeds[0] = 1;
        let mut work = ZoneWork::default();
        assert_eq!(
            cache.target(
                &map,
                cell(0, 0),
                cell(1, 0),
                &SearchProfile {
                    surfaces: 1,
                    corner_mode: engine_schema::CornerMode::Strict,
                    speed_by_land: &speeds,
                    nav_clearance: 1,
                },
                |_| false,
                &mut work
            ),
            Ok(cell(1, 0))
        );
        assert_eq!(work.built_cells, 2);
    }

    #[test]
    fn diagonal_needs_both_speed_allowed_sides_and_crossing_edges() {
        let mut closed = terrain(0);
        closed.edges &= !1;
        let map = StaticMap::from_cells(vec![
            (cell(0, 0), closed),
            (cell(1, 0), terrain(2)),
            (cell(0, 1), terrain(0)),
            (cell(1, 1), terrain(0)),
        ])
        .unwrap();
        let mut speeds = [1; 9];
        speeds[2] = 0;
        let mut work = ZoneWork::default();
        let mut cache = ZoneCache::default();
        assert_eq!(
            cache.target(
                &map,
                cell(0, 0),
                cell(1, 1),
                &SearchProfile {
                    surfaces: 1,
                    corner_mode: engine_schema::CornerMode::Strict,
                    speed_by_land: &speeds,
                    nav_clearance: 1,
                },
                |_| false,
                &mut work
            ),
            Ok(cell(1, 1))
        );
        // The cardinal route through (0,1) remains available.
        assert_eq!(work.rejected, 0);
        let map = StaticMap::from_cells(vec![
            (cell(0, 0), terrain(0)),
            (cell(1, 0), terrain(2)),
            (cell(0, 1), terrain(2)),
            (cell(1, 1), terrain(0)),
        ])
        .unwrap();
        let mut cache = ZoneCache::default();
        let mut work = ZoneWork::default();
        assert_eq!(
            cache.target(
                &map,
                cell(0, 0),
                cell(1, 1),
                &SearchProfile {
                    surfaces: 1,
                    corner_mode: engine_schema::CornerMode::Strict,
                    speed_by_land: &speeds,
                    nav_clearance: 1,
                },
                |_| false,
                &mut work
            ),
            Ok(cell(0, 0))
        );
        assert_eq!(work.rejected, 1);
    }

    #[test]
    fn bounded_projection_reports_budget_without_searching_original_target() {
        let cells = (0..512)
            .flat_map(|y| {
                (0..512).map(move |x| {
                    let mut t = terrain(0);
                    if x == 0 && y == 0 {
                        t.edges = 0;
                    }
                    (cell(x, y), t)
                })
            })
            .collect();
        let map = StaticMap::from_cells(cells).unwrap();
        let mut cache = ZoneCache::default();
        let mut work = ZoneWork::default();
        assert_eq!(
            cache.target(
                &map,
                cell(0, 0),
                cell(511, 511),
                &SearchProfile {
                    surfaces: 1,
                    corner_mode: engine_schema::CornerMode::Strict,
                    speed_by_land: &[1; 9],
                    nav_clearance: 1,
                },
                |_| false,
                &mut work
            ),
            Err(SearchFailure::Budget)
        );
        assert_eq!(work.rejected, 1);
        assert_eq!(work.projection_checks, PROJECTION_LIMIT);
    }
}
