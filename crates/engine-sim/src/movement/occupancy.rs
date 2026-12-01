// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{CellCoord, SlotHandle};

#[derive(Default)]
pub(super) struct MotionReservations {
    overrides: Vec<Option<bool>>,
    touched: Vec<usize>,
}

impl MotionReservations {
    pub(super) fn start(&mut self, occupancy: &Occupancy) {
        self.overrides.resize(occupancy.owners.len(), None);
        for index in self.touched.drain(..) {
            self.overrides[index] = None;
        }
    }

    pub(super) fn occupied(&self, occupancy: &Occupancy, cell: CellCoord) -> bool {
        let index = occupancy.index(cell);
        self.overrides[index].unwrap_or_else(|| occupancy.owners[index].is_some())
    }

    pub(super) fn set(&mut self, occupancy: &Occupancy, cell: CellCoord, occupied: bool) {
        let index = occupancy.index(cell);
        if self.overrides[index].replace(occupied).is_none() {
            self.touched.push(index);
        }
    }
}

#[derive(Default)]
pub(super) struct Occupancy {
    bounds: Option<engine_map::CellBounds>,
    owners: Vec<Option<SlotHandle>>,
}
impl Occupancy {
    pub(super) fn new(bounds: Option<engine_map::CellBounds>) -> Self {
        Self {
            bounds,
            owners: vec![None; bounds.map_or(0, |b| b.len())],
        }
    }
    pub(super) fn owner(&self, cell: CellCoord) -> Option<SlotHandle> {
        self.bounds
            .and_then(|b| b.index(cell))
            .and_then(|i| self.owners[i.as_usize()])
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
    pub(super) fn remove(&mut self, cell: CellCoord, entity: SlotHandle) {
        let index = self.index(cell);
        assert_eq!(self.owners[index], Some(entity), "occupancy owner mismatch");
        self.owners[index] = None;
    }
}
