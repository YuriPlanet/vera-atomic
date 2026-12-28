// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Immutable chunked terrain for deterministic simulation.
#![forbid(unsafe_code)]

use std::fmt;

mod ramp;
mod topology;
pub use ramp::{RampSample, matching_edge, sample_ramp};
pub use topology::{NodeIndex, SurfaceCell, SurfaceId, SurfaceLink, SurfaceNode, SurfaceSection};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct CellCoord {
    pub x: i32,
    pub y: i32,
}

/// Dense index within a particular map's bounds.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct CellIndex(usize);
impl CellIndex {
    pub fn as_usize(self) -> usize {
        self.0
    }
}

/// Inclusive rectangular bounds, limited to 512 cells per axis.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CellBounds {
    min: CellCoord,
    width: usize,
    height: usize,
}
impl CellBounds {
    pub fn min(self) -> CellCoord {
        self.min
    }
    pub fn width(self) -> usize {
        self.width
    }
    pub fn height(self) -> usize {
        self.height
    }
    pub fn len(self) -> usize {
        self.width * self.height
    }
    pub fn is_empty(self) -> bool {
        false
    }
    pub fn index(self, cell: CellCoord) -> Option<CellIndex> {
        let x = i64::from(cell.x) - i64::from(self.min.x);
        let y = i64::from(cell.y) - i64::from(self.min.y);
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return None;
        }
        Some(CellIndex(y as usize * self.width + x as usize))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TerrainCell {
    pub height: i16,
    /// Analytic ramp shape: 0 is flat and 1..=20 are supported slopes.
    pub ramp: u8,
    pub blocked: bool,
    pub edges: u8,
    /// Stable material code: Clear, Road, Rough, Water, Beach, Rock, Cliff, Ice, Paving.
    pub land_type: u8,
}
impl TerrainCell {
    /// Material codes and contact bits are shared with engine_schema::SurfaceMask.
    /// An invalid material never selects a surface. Air is not a map substrate.
    pub const fn surface_bit(land_type: u8) -> u8 {
        match land_type {
            3 => 2,             // Water
            4 => 8,             // Beach
            0..=2 | 5..=8 => 1, // Ground
            _ => 0,
        }
    }

    /// Contact permissions never remove a hard obstacle.
    pub fn allows_surface(self, surfaces: u8) -> bool {
        !self.blocked && surfaces & Self::surface_bit(self.land_type) != 0
    }
}

#[derive(Debug)]
pub struct MapError {
    pub source: String,
    pub section: String,
    pub cell: Option<CellCoord>,
    pub reason: String,
}
impl MapError {
    pub(crate) fn new(
        source: impl Into<String>,
        section: impl Into<String>,
        cell: Option<CellCoord>,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            source: source.into(),
            section: section.into(),
            cell,
            reason: reason.into(),
        }
    }
}
impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} [{}]", self.source, self.section)?;
        if let Some(c) = self.cell {
            write!(f, " ({}, {})", c.x, c.y)?;
        }
        write!(f, ": {}", self.reason)
    }
}
impl std::error::Error for MapError {}

// Exactly eight bytes per slot, including occupancy. Chunks use Euclidean
// division so negative coordinates have the same stable layout as positive ones.
#[derive(Clone, Copy, Default)]
struct Slot {
    height: i16,
    edges: u8,
    flags: u8,
    land_type: u8,
    ramp: u8,
    _reserved: [u8; 2],
}
const _: () = assert!(std::mem::size_of::<Slot>() == 8);
impl Slot {
    fn from_cell(cell: TerrainCell) -> Self {
        Self {
            height: cell.height,
            edges: cell.edges,
            flags: 1 | (u8::from(cell.blocked) << 1),
            land_type: cell.land_type,
            ramp: cell.ramp,
            _reserved: [0; 2],
        }
    }
    fn cell(self) -> Option<TerrainCell> {
        (self.flags & 1 != 0).then_some(TerrainCell {
            ramp: self.ramp,
            height: self.height,
            blocked: self.flags & 2 != 0,
            edges: self.edges,
            land_type: self.land_type,
        })
    }
}

#[derive(Clone, Default)]
pub struct StaticMap {
    retains_outside_playable: bool,
    has_outside_playable_cells: bool,
    playable_bounds: Option<CellBounds>,
    bounds: Option<CellBounds>,
    min_chunk: (i32, i32),
    chunk_height: usize,
    chunks: Vec<Option<Box<[Slot; 64]>>>,
    topology: topology::Topology,
}
fn locate(c: CellCoord) -> ((i32, i32), usize) {
    (
        (c.x.div_euclid(8), c.y.div_euclid(8)),
        (c.y.rem_euclid(8) * 8 + c.x.rem_euclid(8)) as usize,
    )
}
impl StaticMap {
    /// Apply authored base terrain without erasing playability, fixture or surface metadata.
    pub fn replace_base(&mut self, coord: CellCoord, cell: TerrainCell) -> Result<(), MapError> {
        if cell.ramp > 20
            || cell.edges > 15
            || TerrainCell::surface_bit(cell.land_type) == 0
            || self.cell(coord).is_none()
            || (self.fixture_anchor(coord) && !cell.blocked)
        {
            return Err(MapError::new(
                "cells",
                "terrain",
                Some(coord),
                "invalid base cell replacement",
            ));
        }
        let (key, index) = locate(coord);
        let chunk = self.chunk_index(key).unwrap();
        let slot = &mut self.chunks[chunk].as_mut().unwrap()[index];
        let flags = slot.flags & !3;
        *slot = Slot::from_cell(cell);
        slot.flags |= flags;
        Ok(())
    }
    /// Override only height and ramp on existing base cells, retaining map metadata.
    pub fn with_terrain_overrides(
        mut self,
        overrides: &[(CellCoord, Option<i16>, u8)],
    ) -> Result<Self, MapError> {
        for &(coord, height, ramp) in overrides {
            if ramp > 20 {
                return Err(MapError::new(
                    "cells",
                    "terrain",
                    Some(coord),
                    "invalid ramp",
                ));
            }
            let Some(mut terrain) = self.cell(coord) else {
                return Err(MapError::new(
                    "cells",
                    "terrain",
                    Some(coord),
                    "terrain override cell is absent",
                ));
            };
            terrain.ramp = ramp;
            if let Some(height) = height {
                terrain.height = height;
            }
            let (key, index) = locate(coord);
            let chunk = self.chunk_index(key).expect("existing terrain chunk");
            let slot = &mut self.chunks[chunk].as_mut().expect("existing terrain chunk")[index];
            slot.height = terrain.height;
            slot.ramp = terrain.ramp;
        }
        Ok(self)
    }

    pub fn from_cells(cells: Vec<(CellCoord, TerrainCell)>) -> Result<Self, MapError> {
        let mut map = Self::default();
        if let Some((first, _)) = cells.first() {
            let (mut min, mut max) = (*first, *first);
            for (coord, _) in &cells {
                min.x = min.x.min(coord.x);
                min.y = min.y.min(coord.y);
                max.x = max.x.max(coord.x);
                max.y = max.y.max(coord.y);
            }
            let width = i64::from(max.x) - i64::from(min.x) + 1;
            let height = i64::from(max.y) - i64::from(min.y) + 1;
            if width > 512 || height > 512 {
                return Err(MapError::new(
                    "cells",
                    "terrain",
                    None,
                    "map bounds exceed 512 cells per axis",
                ));
            }
            map.bounds = Some(CellBounds {
                min,
                width: width as usize,
                height: height as usize,
            });
            map.playable_bounds = map.bounds;
            map.min_chunk = (min.x.div_euclid(8), min.y.div_euclid(8));
            let chunk_width = (max.x.div_euclid(8) - map.min_chunk.0 + 1) as usize;
            map.chunk_height = (max.y.div_euclid(8) - map.min_chunk.1 + 1) as usize;
            map.chunks = vec![None; chunk_width * map.chunk_height];
        }
        for (coord, cell) in cells {
            if cell.ramp > 20 {
                return Err(MapError::new(
                    "cells",
                    "terrain",
                    Some(coord),
                    "invalid ramp",
                ));
            }
            if TerrainCell::surface_bit(cell.land_type) == 0 {
                return Err(MapError::new(
                    "cells",
                    "terrain",
                    Some(coord),
                    "invalid land type",
                ));
            }
            if cell.edges & !15 != 0 {
                return Err(MapError::new(
                    "cells",
                    "terrain",
                    Some(coord),
                    "invalid edge mask",
                ));
            }
            let (key, index) = locate(coord);
            let chunk_index = map.chunk_index(key).expect("cell within bounds");
            let chunk =
                map.chunks[chunk_index].get_or_insert_with(|| Box::new([Slot::default(); 64]));
            if chunk[index].cell().is_some() {
                return Err(MapError::new(
                    "cells",
                    "terrain",
                    Some(coord),
                    "duplicate cell",
                ));
            }
            chunk[index] = Slot::from_cell(cell);
        }
        map.rebuild_clearance();
        Ok(map)
    }
    /// Construct a map with an explicit playable classification for each authored cell.
    /// Outside cells exist in the map; absent coordinates remain absent.
    pub fn from_cells_with_playability(
        cells: Vec<(CellCoord, TerrainCell, bool)>,
    ) -> Result<Self, MapError> {
        let mut outside = Vec::new();
        let mut playable_extent: Option<(CellCoord, CellCoord)> = None;
        let terrain = cells
            .into_iter()
            .map(|(coord, cell, playable)| {
                if !playable {
                    outside.push(coord);
                } else if let Some((min, max)) = &mut playable_extent {
                    min.x = min.x.min(coord.x);
                    min.y = min.y.min(coord.y);
                    max.x = max.x.max(coord.x);
                    max.y = max.y.max(coord.y);
                } else {
                    playable_extent = Some((coord, coord));
                }
                (coord, cell)
            })
            .collect();
        let mut map = Self::from_cells(terrain)?;
        map.retains_outside_playable = true;
        map.has_outside_playable_cells = !outside.is_empty();
        map.playable_bounds = playable_extent.map(|(min, max)| CellBounds {
            min,
            width: (i64::from(max.x) - i64::from(min.x) + 1) as usize,
            height: (i64::from(max.y) - i64::from(min.y) + 1) as usize,
        });
        for coord in outside {
            let (key, index) = locate(coord);
            let chunk_index = map.chunk_index(key).expect("outside cell in bounds");
            map.chunks[chunk_index]
                .as_mut()
                .expect("outside cell present")[index]
                .flags |= 4;
        }
        Ok(map)
    }
    /// Bounding rectangle of present playable terrain, independent of outside cells.
    pub fn playable_bounds(&self) -> Option<CellBounds> {
        self.playable_bounds
    }
    /// Whether the importer retained authored cells beyond the playable boundary.
    pub fn retains_outside_playable(&self) -> bool {
        self.retains_outside_playable
    }
    /// Whether any authored or materialized terrain cell is outside the playable area.
    /// This is distinct from retaining outside terrain during import: an import
    /// may retain it while the input contains no outside cells.
    pub fn has_outside_playable_cells(&self) -> bool {
        self.has_outside_playable_cells
    }
    /// A map author can anchor a static occupant on an otherwise impassable
    /// substrate. This does not grant traversal or dynamic placement.
    pub fn with_fixture_anchors(mut self, cells: &[CellCoord]) -> Result<Self, MapError> {
        for &cell in cells {
            if self.is_playable(cell) != Some(true)
                || !self.cell(cell).is_some_and(|t| t.blocked)
                || self.fixture_anchor(cell)
                || self.clipped_structure_only(cell)
            {
                return Err(MapError::new(
                    "map",
                    "fixture",
                    Some(cell),
                    "expected unique blocked playable ground",
                ));
            }
            let (key, index) = locate(cell);
            let chunk = self.chunk_index(key).expect("validated fixture");
            self.chunks[chunk].as_mut().expect("validated fixture")[index].flags |= 16;
        }
        Ok(self)
    }

    pub fn fixture_anchor(&self, cell: CellCoord) -> bool {
        let (key, index) = locate(cell);
        self.chunk_index(key)
            .and_then(|i| self.chunks.get(i))
            .and_then(Option::as_ref)
            .is_some_and(|chunk| chunk[index].flags & 16 != 0)
    }

    /// Mark cells whose only static blocker is a projected, clipped structure.
    pub fn with_clipped_structure_only(mut self, cells: &[CellCoord]) -> Self {
        if !self.retains_outside_playable {
            return self;
        }
        for &coord in cells {
            if !self.cell(coord).is_some_and(|cell| cell.blocked) {
                continue;
            }
            let (key, index) = locate(coord);
            let chunk_index = self.chunk_index(key).expect("cell exists");
            self.chunks[chunk_index].as_mut().expect("cell exists")[index].flags |= 8;
        }
        self
    }
    /// Whether removing clipped structure occupancy would make this cell unblocked.
    pub fn clipped_structure_only(&self, coord: CellCoord) -> bool {
        let Some((chunk, index)) =
            self.bounds
                .and_then(|bounds| bounds.index(coord))
                .and_then(|_| {
                    let (key, index) = locate(coord);
                    Some((self.chunks.get(self.chunk_index(key)?)?.as_ref()?, index))
                })
        else {
            return false;
        };
        chunk[index].flags & 8 != 0
    }
    /// None means no terrain was authored or materialized at this coordinate.
    pub fn is_playable(&self, coord: CellCoord) -> Option<bool> {
        self.bounds?.index(coord)?;
        let (key, index) = locate(coord);
        let slot = self.chunks.get(self.chunk_index(key)?)?.as_ref()?[index];
        slot.cell()?;
        Some(slot.flags & 4 == 0)
    }
    pub fn bounds(&self) -> Option<CellBounds> {
        self.bounds
    }
    fn chunk_index(&self, key: (i32, i32)) -> Option<usize> {
        let x = i64::from(key.0) - i64::from(self.min_chunk.0);
        let y = i64::from(key.1) - i64::from(self.min_chunk.1);
        if x < 0 || y < 0 || y >= self.chunk_height as i64 {
            return None;
        }
        let index = (x as usize)
            .checked_mul(self.chunk_height)?
            .checked_add(y as usize)?;
        (index < self.chunks.len()).then_some(index)
    }
    pub fn cell(&self, coord: CellCoord) -> Option<TerrainCell> {
        self.bounds?.index(coord)?;
        let (key, index) = locate(coord);
        self.chunks.get(self.chunk_index(key)?)?.as_ref()?[index].cell()
    }
    pub fn cells(&self) -> impl Iterator<Item = (CellCoord, TerrainCell)> + '_ {
        self.chunks
            .iter()
            .enumerate()
            .flat_map(|(chunk_index, chunk)| {
                let cx = self.min_chunk.0 + (chunk_index / self.chunk_height) as i32;
                let cy = self.min_chunk.1 + (chunk_index % self.chunk_height) as i32;
                chunk.iter().flat_map(move |chunk| {
                    chunk.iter().enumerate().filter_map(move |(i, slot)| {
                        slot.cell().map(|cell| {
                            (
                                CellCoord {
                                    x: cx * 8 + (i % 8) as i32,
                                    y: cy * 8 + (i / 8) as i32,
                                },
                                cell,
                            )
                        })
                    })
                })
            })
    }
    pub fn can_cross(&self, from: CellCoord, to: CellCoord) -> bool {
        self.can_cross_surfaces(from, to, 1)
    }
    /// Cross one adjacent cell, requiring both cardinal paths for a diagonal.
    pub fn can_cross_surfaces(&self, from: CellCoord, to: CellCoord, surfaces: u8) -> bool {
        self.can_cross_surfaces_with_corner(from, to, surfaces, false)
    }

    /// Loose diagonals check both endpoints and their directional edge bits.
    pub fn can_cross_surfaces_with_corner(
        &self,
        from: CellCoord,
        to: CellCoord,
        surfaces: u8,
        loose: bool,
    ) -> bool {
        let delta = (
            i64::from(to.x) - i64::from(from.x),
            i64::from(to.y) - i64::from(from.y),
        );
        if delta.0.abs() == 1 && delta.1.abs() == 1 {
            if loose {
                let (Some(a), Some(b)) = (self.cell(from), self.cell(to)) else {
                    return false;
                };
                let x = if delta.0 > 0 { (0, 2) } else { (2, 0) };
                let y = if delta.1 > 0 { (1, 3) } else { (3, 1) };
                return a.allows_surface(surfaces)
                    && b.allows_surface(surfaces)
                    && a.edges & (1 << x.0) != 0
                    && b.edges & (1 << x.1) != 0
                    && a.edges & (1 << y.0) != 0
                    && b.edges & (1 << y.1) != 0;
            }
            let x = CellCoord { x: to.x, y: from.y };
            let y = CellCoord { x: from.x, y: to.y };
            return self.can_cross_surfaces(from, x, surfaces)
                && self.can_cross_surfaces(x, to, surfaces)
                && self.can_cross_surfaces(from, y, surfaces)
                && self.can_cross_surfaces(y, to, surfaces);
        }
        let (a, b) = match delta {
            (1, 0) => (0, 2),
            (0, 1) => (1, 3),
            (-1, 0) => (2, 0),
            (0, -1) => (3, 1),
            _ => return false,
        };
        match (self.cell(from), self.cell(to)) {
            (Some(x), Some(y)) => {
                x.allows_surface(surfaces)
                    && y.allows_surface(surfaces)
                    && x.edges & (1 << a) != 0
                    && y.edges & (1 << b) != 0
            }
            _ => false,
        }
    }
    pub fn fingerprint(&self) -> u64 {
        let mut hash = 0xcbf29ce484222325u64;
        for (coord, cell) in self.cells() {
            for byte in coord
                .x
                .to_le_bytes()
                .into_iter()
                .chain(coord.y.to_le_bytes())
                .chain(cell.height.to_le_bytes())
                .chain([
                    u8::from(cell.blocked)
                        | (u8::from(cell.blocked && self.fixture_anchor(coord)) << 1),
                    cell.edges,
                    cell.land_type,
                    cell.ramp,
                ])
            {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
            }
        }
        if !self.retains_outside_playable {
            return self.hash_topology(hash);
        }
        // Keep the historical fingerprint for maps without outside cells.
        // Outside classifications must participate in replay map identity.
        for (coord, _) in self
            .cells()
            .filter(|(coord, _)| self.is_playable(*coord) == Some(false))
        {
            for byte in [0xff, 0x50]
                .into_iter()
                .chain(coord.x.to_le_bytes())
                .chain(coord.y.to_le_bytes())
            {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
            }
        }
        for (coord, _) in self
            .cells()
            .filter(|(coord, _)| self.clipped_structure_only(*coord))
        {
            for byte in [0xff, 0x53]
                .into_iter()
                .chain(coord.x.to_le_bytes())
                .chain(coord.y.to_le_bytes())
            {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
            }
        }
        self.hash_topology(hash)
    }
}

mod base64;
mod lcw;
mod lzo;
pub mod native;
pub mod retail;
pub mod theater;

#[cfg(test)]
mod corner_tests {
    use super::*;

    #[test]
    fn shore_clearance_respects_each_surface_and_each_corner() {
        let cells = [
            CellCoord { x: 0, y: 0 },
            CellCoord { x: 1, y: 0 },
            CellCoord { x: 0, y: 1 },
            CellCoord { x: 1, y: 1 },
        ];
        let beach = TerrainCell {
            height: 0,
            ramp: 0,
            blocked: false,
            edges: 15,
            land_type: 4,
        };
        let base = cells.map(|cell| (cell, beach));
        let map = StaticMap::from_cells(base.to_vec()).unwrap();
        let origin = SurfaceNode {
            surface: SurfaceId(0),
            cell: cells[0],
        };
        assert_eq!(map.clearance(origin), 2);
        assert!(map.can_cross_surfaces(cells[0], cells[3], 8));
        assert!(!map.can_cross_surfaces_with_corner(cells[0], cells[3], 7, true));
        for land_type in [0, 3] {
            for pos in 1..=3 {
                let mut mixed = base;
                mixed[pos].1.land_type = land_type;
                let map = StaticMap::from_cells(mixed.to_vec()).unwrap();
                assert_eq!(map.clearance(origin), 1);
                assert!(!map.can_cross_surfaces(cells[0], cells[3], 8));
                assert!(map.can_cross_surfaces(cells[0], cells[3], 11));
                let extra = base.map(|(cell, terrain)| SurfaceCell {
                    node: SurfaceNode {
                        surface: SurfaceId(1),
                        cell,
                    },
                    terrain,
                });
                let map = map.with_topology(extra.to_vec(), vec![]).unwrap();
                assert_eq!(map.clearance(origin), 1);
                assert_eq!(map.clearance(extra[0].node), 2);
            }
        }
        for land_type in [9, u8::MAX] {
            let terrain = TerrainCell { land_type, ..beach };
            assert!(!terrain.allows_surface(u8::MAX));
            assert!(StaticMap::from_cells(vec![(origin.cell, terrain)]).is_err());
            assert!(map.clone().replace_base(origin.cell, terrain).is_err());
            let extra = SurfaceCell {
                node: SurfaceNode {
                    surface: SurfaceId(1),
                    ..origin
                },
                terrain,
            };
            assert!(map.clone().with_topology(vec![extra], vec![]).is_err());
        }
    }

    #[test]
    fn loose_diagonal_preserves_endpoints_and_directional_edges() {
        let c = |x, y| CellCoord { x, y };
        let ground = TerrainCell {
            ramp: 0,
            height: 0,
            blocked: false,
            edges: 15,
            land_type: 0,
        };
        let wall = TerrainCell {
            blocked: true,
            ..ground
        };
        let map = StaticMap::from_cells(vec![
            (c(0, 0), ground),
            (c(1, 0), wall),
            (c(0, 1), wall),
            (c(1, 1), ground),
        ])
        .unwrap();
        assert!(!map.can_cross_surfaces(c(0, 0), c(1, 1), 1));
        assert!(map.can_cross_surfaces_with_corner(c(0, 0), c(1, 1), 1, true));
        let closed = TerrainCell {
            edges: ground.edges & !1,
            ..ground
        };
        let map = StaticMap::from_cells(vec![
            (c(0, 0), closed),
            (c(1, 0), ground),
            (c(0, 1), ground),
            (c(1, 1), ground),
        ])
        .unwrap();
        assert!(!map.can_cross_surfaces_with_corner(c(0, 0), c(1, 1), 1, true));
        assert!(!map.can_cross_surfaces_with_corner(c(1, 1), c(0, 0), 1, true));
    }
}

#[cfg(test)]
mod merge_navigation_tests {
    use super::*;

    #[test]
    fn outside_classification_and_surface_topology_both_affect_identity() {
        let inside = CellCoord { x: 0, y: 0 };
        let outside = CellCoord { x: 1, y: 0 };
        let terrain = TerrainCell {
            ramp: 0,
            height: 0,
            blocked: false,
            edges: 15,
            land_type: 0,
        };
        let plain = StaticMap::from_cells(vec![(inside, terrain), (outside, terrain)]).unwrap();
        let clipped = StaticMap::from_cells_with_playability(vec![
            (inside, terrain, true),
            (outside, terrain, false),
        ])
        .unwrap();
        let surface = SurfaceCell {
            node: SurfaceNode {
                surface: SurfaceId(1),
                cell: outside,
            },
            terrain,
        };
        let plain_topology = plain.clone().with_topology(vec![surface], vec![]).unwrap();
        let clipped_topology = clipped
            .clone()
            .with_topology(vec![surface], vec![])
            .unwrap();
        assert_eq!(clipped_topology.is_playable(outside), Some(false));
        assert_eq!(clipped_topology.surface_cell(surface.node), Some(terrain));
        assert_eq!(clipped_topology.clearance(surface.node), 1);
        assert_ne!(plain.fingerprint(), plain_topology.fingerprint());
        assert_ne!(clipped.fingerprint(), clipped_topology.fingerprint());
        assert_ne!(plain_topology.fingerprint(), clipped_topology.fingerprint());
    }
}

#[cfg(test)]
mod outside_presence_tests {
    use super::*;

    #[test]
    fn outside_presence_distinguishes_import_mode_and_interior_holes() {
        let t = TerrainCell {
            ramp: 0,
            height: 0,
            blocked: false,
            edges: 15,
            land_type: 0,
        };
        let a = CellCoord { x: 0, y: 0 };
        let b = CellCoord { x: 2, y: 2 };
        let middle = CellCoord { x: 1, y: 1 };
        let plain = StaticMap::from_cells(vec![(a, t), (b, t), (middle, t)]).unwrap();
        let retained = StaticMap::from_cells_with_playability(vec![
            (a, t, true),
            (b, t, true),
            (middle, t, true),
        ])
        .unwrap();
        assert!(!plain.retains_outside_playable());
        assert!(retained.retains_outside_playable());
        assert!(!plain.has_outside_playable_cells());
        assert!(!retained.has_outside_playable_cells());
        assert_eq!(plain.fingerprint(), retained.fingerprint());
        let empty = StaticMap::from_cells_with_playability(vec![]).unwrap();
        assert!(empty.retains_outside_playable());
        assert!(!empty.has_outside_playable_cells());
        let outside = StaticMap::from_cells_with_playability(vec![
            (a, t, true),
            (b, t, true),
            (middle, t, false),
        ])
        .unwrap();
        assert_eq!(outside.playable_bounds(), outside.bounds());
        assert_eq!(outside.is_playable(middle), Some(false));
        assert!(outside.has_outside_playable_cells());
        assert_ne!(outside.fingerprint(), retained.fingerprint());
        let node = SurfaceNode {
            surface: SurfaceId(1),
            cell: middle,
        };
        let layered = outside
            .with_topology(vec![SurfaceCell { node, terrain: t }], vec![])
            .unwrap();
        assert!(layered.has_outside_playable_cells());
        assert_eq!(layered.is_playable(middle), Some(false));
    }
}
