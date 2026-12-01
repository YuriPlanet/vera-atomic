// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Map-bounded spatial index and budgeted area candidate traversal.
use super::{CellCoord, Position, SlotHandle, StaticMap};
use engine_map::CellBounds;

pub(super) fn spend(budget: &mut usize) -> Result<(), ()> {
    if *budget == 0 {
        return Err(());
    }
    *budget -= 1;
    Ok(())
}

/// Squared Q32.32 distance, or none when arbitrary coordinates overflow.
pub(super) fn distance_squared(a: Position, b: Position) -> Option<i128> {
    let dx = i128::from(a.x.to_bits()) - i128::from(b.x.to_bits());
    let dy = i128::from(a.y.to_bits()) - i128::from(b.y.to_bits());
    dx.checked_mul(dx)?.checked_add(dy.checked_mul(dy)?)
}

/// Generic circular search geometry in Q32.32 map cells.
#[derive(Clone, Copy)]
pub(super) struct SearchArea {
    origin: Position,
    radius: i64,
}
impl SearchArea {
    pub(super) fn new(origin: Position, radius: i64) -> Result<Self, ()> {
        if radius < 0 {
            return Err(());
        }
        Ok(Self { origin, radius })
    }
    pub(super) fn distance(&self, position: Position) -> Option<i128> {
        let distance = distance_squared(self.origin, position)?;
        (distance <= i128::from(self.radius) * i128::from(self.radius)).then_some(distance)
    }
}

pub(super) struct SpatialIndex {
    bounds: Option<CellBounds>,
    width: usize,
    height: usize,
    chunks: Vec<Vec<u32>>,
}
impl SpatialIndex {
    pub(super) fn new(map: Option<&StaticMap>) -> Self {
        let bounds = map.and_then(StaticMap::bounds);
        let width = bounds.map_or(0, |b| b.width().div_ceil(8));
        let height = bounds.map_or(0, |b| b.height().div_ceil(8));
        Self {
            bounds,
            width,
            height,
            chunks: vec![Vec::new(); width * height],
        }
    }
    fn chunk(&self, cell: CellCoord) -> Option<usize> {
        let bounds = self.bounds?;
        bounds.index(cell)?;
        let x = (i64::from(cell.x) - i64::from(bounds.min().x)) as usize / 8;
        let y = (i64::from(cell.y) - i64::from(bounds.min().y)) as usize / 8;
        Some(y * self.width + x)
    }
    pub(super) fn insert(&mut self, entity: SlotHandle, pos: Position) {
        if let Some(index) = self.chunk(pos.cell_floor()) {
            let row = &mut self.chunks[index];
            let at = row.binary_search(&entity.slot).unwrap_err();
            row.insert(at, entity.slot);
        }
    }
    pub(super) fn remove(&mut self, entity: SlotHandle, pos: Position) {
        if let Some(index) = self.chunk(pos.cell_floor()) {
            let row = &mut self.chunks[index];
            if let Ok(at) = row.binary_search(&entity.slot) {
                row.remove(at);
            }
        }
    }
    pub(super) fn moved(&mut self, entity: SlotHandle, old: Position, new: Position) {
        if self.chunk(old.cell_floor()) != self.chunk(new.cell_floor()) {
            self.remove(entity, old);
            self.insert(entity, new);
        }
    }
    /// Visits bounding-chunk candidates in canonical order; callers validate exact geometry.
    pub(super) fn visit(
        &self,
        area: SearchArea,
        budget: &mut usize,
        mut visit: impl FnMut(u32, &mut usize) -> Result<(), ()>,
    ) -> Result<(), ()> {
        let Some(bounds) = self.bounds else {
            return Ok(());
        };
        let radius_cells = (i128::from(area.radius) + ((1i128 << 32) - 1)) >> 32;
        let radius_cells = radius_cells as i64;
        let center = area.origin.cell_floor();
        let min = bounds.min();
        let left = (i64::from(center.x) - radius_cells - i64::from(min.x))
            .div_euclid(8)
            .max(0) as usize;
        let top = (i64::from(center.y) - radius_cells - i64::from(min.y))
            .div_euclid(8)
            .max(0) as usize;
        let right = ((i64::from(center.x) + radius_cells - i64::from(min.x))
            .div_euclid(8)
            .max(0) as usize)
            .min(self.width - 1);
        let bottom = ((i64::from(center.y) + radius_cells - i64::from(min.y))
            .div_euclid(8)
            .max(0) as usize)
            .min(self.height - 1);
        for y in top..=bottom {
            for x in left..=right {
                spend(budget)?;
                for &slot in &self.chunks[y * self.width + x] {
                    spend(budget)?;
                    visit(slot, budget)?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::TerrainCell;
    use engine_math::SimFixed;
    fn p(x: i32, y: i32) -> Position {
        Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
        }
    }
    #[test]
    fn area_candidates_follow_map_bounds_and_lifecycle_with_budget() {
        let map = StaticMap::from_cells(vec![
            (
                CellCoord { x: -2, y: -2 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 7, y: 7 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
        ])
        .unwrap();
        let mut index = SpatialIndex::new(Some(&map));
        let a = SlotHandle {
            slot: 4,
            generation: 0,
        };
        let b = SlotHandle {
            slot: 1,
            generation: 0,
        };
        index.insert(a, p(-1, -1));
        index.insert(b, p(0, 0));
        let mut found = Vec::new();
        let mut budget = 20;
        index
            .visit(
                SearchArea::new(p(0, 0), 1i64 << 32).unwrap(),
                &mut budget,
                |slot, _| {
                    found.push(slot);
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(found, vec![1, 4]);
        index.moved(a, p(-1, -1), p(7, 7));
        found.clear();
        let mut budget = 20;
        index
            .visit(
                SearchArea::new(p(0, 0), 1i64 << 32).unwrap(),
                &mut budget,
                |slot, _| {
                    found.push(slot);
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(found, vec![1]);
        index.remove(b, p(0, 0));
        let mut budget = 1;
        assert!(
            index
                .visit(
                    SearchArea::new(p(7, 7), 0).unwrap(),
                    &mut budget,
                    |_, _| Ok(())
                )
                .is_err()
        );
        assert!(distance_squared(p(-1, -1), p(0, 0)).is_some());
    }
}
