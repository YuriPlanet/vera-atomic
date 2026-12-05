// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{CellCoord, SlotHandle};

#[derive(Default)]
pub(super) struct MotionReservations {
    overrides: Vec<Option<bool>>,
    touched: Vec<usize>,
    nonexclusive: bool,
}

impl MotionReservations {
    pub(super) fn start(&mut self, occupancy: &Occupancy) {
        self.overrides.resize(occupancy.owners.len(), None);
        for index in self.touched.drain(..) {
            self.overrides[index] = None;
        }
    }

    pub(super) fn occupied(&self, occupancy: &Occupancy, cell: CellCoord) -> bool {
        if self.nonexclusive {
            return false;
        }
        let index = occupancy.index(cell);
        self.overrides[index].unwrap_or_else(|| occupancy.owners[index].is_some())
    }

    pub(super) fn set(&mut self, occupancy: &Occupancy, cell: CellCoord, occupied: bool) {
        if self.nonexclusive {
            return;
        }
        let index = occupancy.index(cell);
        if self.overrides[index].replace(occupied).is_none() {
            self.touched.push(index);
        }
    }
    pub(super) fn set_nonexclusive(&mut self, nonexclusive: bool) {
        self.nonexclusive = nonexclusive;
    }
}

#[derive(Default)]
pub(super) struct Occupancy {
    bounds: Option<engine_map::CellBounds>,
    owners: Vec<Option<SlotHandle>>,
    footprint_words: Vec<u64>,
    footprint_count: usize,
    /// Stationary ground occupants used by the rebuildable zone index.
    structural_words: Vec<u64>,
    structural_count: usize,
}
impl Occupancy {
    pub(super) fn new(bounds: Option<engine_map::CellBounds>) -> Self {
        Self {
            bounds,
            owners: vec![None; bounds.map_or(0, |b| b.len())],
            footprint_words: vec![0; bounds.map_or(0, |b| b.len().div_ceil(64))],
            footprint_count: 0,
            structural_words: vec![0; bounds.map_or(0, |b| b.len().div_ceil(64))],
            structural_count: 0,
        }
    }
    pub(super) fn owner(&self, cell: CellCoord) -> Option<SlotHandle> {
        self.bounds
            .and_then(|b| b.index(cell))
            .and_then(|i| self.owners[i.as_usize()])
    }
    pub(super) fn is_footprint(&self, cell: CellCoord) -> bool {
        self.bounds
            .and_then(|bounds| bounds.index(cell))
            .is_some_and(|index| {
                let index = index.as_usize();
                self.footprint_words[index / 64] & (1_u64 << (index % 64)) != 0
            })
    }
    pub(super) fn is_structural(&self, cell: CellCoord) -> bool {
        self.bounds
            .and_then(|bounds| bounds.index(cell))
            .is_some_and(|index| {
                let index = index.as_usize();
                self.structural_words[index / 64] & (1_u64 << (index % 64)) != 0
            })
    }
    pub(super) fn has_structural(&self) -> bool {
        self.structural_count != 0
    }

    pub(super) fn set_structural(&mut self, cell: CellCoord, value: bool) -> bool {
        let index = self.index(cell);
        let bit = 1_u64 << (index % 64);
        let word = &mut self.structural_words[index / 64];
        let previous = *word & bit != 0;
        if value {
            assert!(
                self.owners[index].is_some(),
                "structural cell has no occupant"
            );
            *word |= bit;
        } else {
            *word &= !bit;
        }
        if previous != value {
            if value {
                self.structural_count += 1;
            } else {
                self.structural_count -= 1;
            }
        }
        previous != value
    }
    fn index(&self, cell: CellCoord) -> usize {
        self.bounds
            .and_then(|b| b.index(cell))
            .expect("occupied cell within map bounds")
            .as_usize()
    }
    pub(super) fn insert(&mut self, cell: CellCoord, entity: SlotHandle) {
        let index = self.index(cell);
        assert!(self.owners[index].is_none(), "cell already occupied");
        self.owners[index] = Some(entity);
    }
    pub(super) fn mark_footprint(&mut self, cell: CellCoord, entity: SlotHandle) {
        let index = self.index(cell);
        assert_eq!(self.owners[index], Some(entity), "footprint owner mismatch");
        let bit = 1_u64 << (index % 64);
        assert_eq!(
            self.footprint_words[index / 64] & bit,
            0,
            "duplicate footprint cell"
        );
        self.footprint_words[index / 64] |= bit;
        self.footprint_count += 1;
    }
    pub(super) fn remove(&mut self, cell: CellCoord, entity: SlotHandle) {
        let index = self.index(cell);
        assert_eq!(self.owners[index], Some(entity), "occupancy owner mismatch");
        self.owners[index] = None;
        let bit = 1_u64 << (index % 64);
        if self.structural_words[index / 64] & bit != 0 {
            self.structural_words[index / 64] &= !bit;
            self.structural_count -= 1;
        }
        if self.footprint_words[index / 64] & bit != 0 {
            self.footprint_words[index / 64] &= !bit;
            self.footprint_count -= 1;
        }
    }

    pub(super) fn has_footprints(&self) -> bool {
        self.footprint_count != 0
    }

    /// Visit only actual multi-cell footprint occupancy in the clipped rectangle.
    pub(super) fn visit_footprints(
        &self,
        first: CellCoord,
        last: CellCoord,
        budget: &mut usize,
        mut visit: impl FnMut(CellCoord, SlotHandle) -> Result<(), ()>,
    ) -> Result<(), ()> {
        let Some(bounds) = self.bounds.filter(|_| self.has_footprints()) else {
            return Ok(());
        };
        for y in first.y..=last.y {
            let start = bounds
                .index(CellCoord { x: first.x, y })
                .ok_or(())?
                .as_usize();
            let end = bounds
                .index(CellCoord { x: last.x, y })
                .ok_or(())?
                .as_usize();
            for word in start / 64..=end / 64 {
                crate::spatial::spend(budget)?;
                let low = if word == start / 64 { start % 64 } else { 0 };
                let high = if word == end / 64 { end % 64 } else { 63 };
                let mut bits =
                    self.footprint_words[word] & (u64::MAX << low) & (u64::MAX >> (63 - high));
                while bits != 0 {
                    crate::spatial::spend(budget)?;
                    let index = word * 64 + bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    let x = i64::from(bounds.min().x) + (index % bounds.width()) as i64;
                    let entity =
                        self.owners[index].expect("occupancy bit and owner stay synchronized");
                    visit(CellCoord { x: x as i32, y }, entity)?;
                }
            }
        }
        Ok(())
    }
}
