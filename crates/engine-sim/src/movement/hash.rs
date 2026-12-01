// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{CellCoord, Movement};

impl Movement {
    pub(crate) fn hash(&self, h: &mut crate::hash::Fnv) {
        h.u64(self.anchors.len() as u64);
        for (slot, anchor) in self.anchors.iter().enumerate() {
            let Some(anchor) = anchor else {
                h.u8(0);
                continue;
            };
            h.u8(1);
            hash_cell_option(h, anchor.cell);
            h.u32(u32::from(anchor.facing));
            let Some(unit) = self.units.get(slot as u32) else {
                h.u8(0);
                continue;
            };
            h.u8(1);
            hash_cell_option(h, unit.reserved);
            h.u8(unit.retries);
            h.u8(unit.replans);
            h.u64(unit.arrivals);
            h.u64(unit.cycles);
            match unit.request {
                Some((frame, entity)) => {
                    h.u8(1);
                    h.u64(frame);
                    h.u32(entity.slot);
                    h.u32(entity.generation);
                }
                None => h.u8(0),
            }
            h.u64(unit.path.len() as u64);
            for &cell in &unit.path {
                hash_cell(h, cell);
            }
            h.u64(unit.orders.len() as u64);
            for order in &unit.orders {
                h.u8(u8::from(order.patrol));
                h.u64(order.index as u64);
                h.u64(order.points.len() as u64);
                for &cell in &order.points {
                    hash_cell(h, cell);
                }
            }
        }
    }
}
fn hash_cell(h: &mut crate::hash::Fnv, cell: CellCoord) {
    h.i64(i64::from(cell.x));
    h.i64(i64::from(cell.y));
}
fn hash_cell_option(h: &mut crate::hash::Fnv, cell: Option<CellCoord>) {
    match cell {
        Some(cell) => {
            h.u8(1);
            hash_cell(h, cell);
        }
        None => h.u8(0),
    }
}
