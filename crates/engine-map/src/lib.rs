//! Immutable chunked terrain for deterministic simulation.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct CellCoord {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TerrainCell {
    pub height: i16,
    pub blocked: bool,
    pub edges: u8,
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
    _reserved: [u8; 4],
}
impl Slot {
    fn from_cell(cell: TerrainCell) -> Self {
        Self {
            height: cell.height,
            edges: cell.edges,
            flags: 1 | (u8::from(cell.blocked) << 1),
            _reserved: [0; 4],
        }
    }
    fn cell(self) -> Option<TerrainCell> {
        (self.flags & 1 != 0).then_some(TerrainCell {
            height: self.height,
            blocked: self.flags & 2 != 0,
            edges: self.edges,
        })
    }
}

#[derive(Clone, Default)]
pub struct StaticMap {
    chunks: BTreeMap<(i32, i32), Box<[Slot; 64]>>,
}
fn locate(c: CellCoord) -> ((i32, i32), usize) {
    (
        (c.x.div_euclid(8), c.y.div_euclid(8)),
        (c.y.rem_euclid(8) * 8 + c.x.rem_euclid(8)) as usize,
    )
}
impl StaticMap {
    pub fn from_cells(cells: Vec<(CellCoord, TerrainCell)>) -> Result<Self, MapError> {
        let mut map = Self::default();
        for (coord, cell) in cells {
            if cell.edges & !15 != 0 {
                return Err(MapError::new(
                    "cells",
                    "terrain",
                    Some(coord),
                    "invalid edge mask",
                ));
            }
            let (key, index) = locate(coord);
            let chunk = map
                .chunks
                .entry(key)
                .or_insert_with(|| Box::new([Slot::default(); 64]));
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
        Ok(map)
    }
    pub fn cell(&self, coord: CellCoord) -> Option<TerrainCell> {
        let (key, index) = locate(coord);
        self.chunks.get(&key).and_then(|chunk| chunk[index].cell())
    }
    pub fn cells(&self) -> impl Iterator<Item = (CellCoord, TerrainCell)> + '_ {
        self.chunks.iter().flat_map(|(&(cx, cy), chunk)| {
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
    }
    pub fn can_cross(&self, from: CellCoord, to: CellCoord) -> bool {
        let delta = (
            i64::from(to.x) - i64::from(from.x),
            i64::from(to.y) - i64::from(from.y),
        );
        let (a, b) = match delta {
            (1, 0) => (0, 2),
            (0, 1) => (1, 3),
            (-1, 0) => (2, 0),
            (0, -1) => (3, 1),
            _ => return false,
        };
        match (self.cell(from), self.cell(to)) {
            (Some(x), Some(y)) => {
                !x.blocked && !y.blocked && x.edges & (1 << a) != 0 && y.edges & (1 << b) != 0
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
                .chain([u8::from(cell.blocked), cell.edges])
            {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
            }
        }
        hash
    }
}

mod base64;
mod lcw;
mod lzo;
pub mod native;
pub mod retail;
pub mod theater;
