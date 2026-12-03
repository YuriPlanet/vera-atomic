// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse per-cell quantities with deterministic, bounded deadline processing.

use super::{hash::Fnv, *};
use engine_map::CellBounds;
use engine_schema::TileResourceId;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub const MAX_ACTIVE_TILE_RESOURCES: usize = 65_536;
const RESOURCES_PER_FRAME: usize = 4096;
const RESOURCE_SPATIAL_WORK_PER_FRAME: usize = 65_536;
const PAGE_SIZE: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileResourceDiagnostic {
    pub frame: u64,
}

/// Read-only resource presentation data. Amount may be zero while a cell
/// remains scheduled for future growth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileResourceView {
    pub cell: CellCoord,
    pub resource: TileResourceId,
    pub amount: i64,
    pub capacity: i64,
}

#[derive(Clone, Copy)]
struct Entry {
    id: TileResourceId,
    amount: i64,
    due: u64,
}

struct Page {
    cells: [Vec<Entry>; PAGE_SIZE],
}

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
struct Deadline {
    frame: u64,
    cell: usize,
    id: TileResourceId,
}

pub(super) struct TileResources {
    bounds: Option<CellBounds>,
    pages: Vec<Option<Box<Page>>>,
    deadlines: BinaryHeap<Reverse<Deadline>>,
    active: usize,
    candidates: Vec<SlotHandle>,
    diagnostic: Option<TileResourceDiagnostic>,
}

impl TileResources {
    pub(super) fn new(map: Option<&StaticMap>, rules: &Rules) -> Result<Self, TileResourceId> {
        let mut result = Self {
            bounds: map.and_then(StaticMap::bounds),
            pages: Vec::new(),
            deadlines: BinaryHeap::new(),
            active: 0,
            candidates: Vec::new(),
            diagnostic: None,
        };
        for (id, def) in rules.tile_resources.iter().enumerate() {
            let id = TileResourceId(id as u32);
            if map.is_none() {
                return Err(id);
            }
            for &(x, y, amount) in &def.cells {
                let cell = CellCoord { x, y };
                if map.and_then(|map| map.cell(cell)).is_none()
                    || result.active == MAX_ACTIVE_TILE_RESOURCES
                    || !result.insert(cell, id, amount, def.interval)
                {
                    return Err(id);
                }
            }
        }
        Ok(result)
    }

    fn index(&self, cell: CellCoord) -> Option<usize> {
        Some(self.bounds?.index(cell)?.as_usize())
    }

    fn cell(&self, index: usize) -> CellCoord {
        let bounds = self.bounds.expect("resources require map bounds");
        CellCoord {
            x: (i64::from(bounds.min().x) + (index % bounds.width()) as i64) as i32,
            y: (i64::from(bounds.min().y) + (index / bounds.width()) as i64) as i32,
        }
    }

    fn entry(&self, index: usize, id: TileResourceId) -> Option<Entry> {
        let entries = &self.pages.get(index / PAGE_SIZE)?.as_ref()?.cells[index % PAGE_SIZE];
        entries
            .binary_search_by_key(&id, |entry| entry.id)
            .ok()
            .map(|at| entries[at])
    }

    fn entry_mut(&mut self, index: usize, id: TileResourceId) -> Option<&mut Entry> {
        let entries =
            &mut self.pages.get_mut(index / PAGE_SIZE)?.as_mut()?.cells[index % PAGE_SIZE];
        let at = entries.binary_search_by_key(&id, |entry| entry.id).ok()?;
        Some(&mut entries[at])
    }

    fn insert(&mut self, cell: CellCoord, id: TileResourceId, amount: i64, due: u64) -> bool {
        let Some(index) = self.index(cell) else {
            return false;
        };
        if self.active == MAX_ACTIVE_TILE_RESOURCES {
            return false;
        }
        if self.pages.len() <= index / PAGE_SIZE {
            self.pages.resize_with(index / PAGE_SIZE + 1, || None);
        }
        let page = self.pages[index / PAGE_SIZE].get_or_insert_with(|| {
            Box::new(Page {
                cells: std::array::from_fn(|_| Vec::new()),
            })
        });
        let entries = &mut page.cells[index % PAGE_SIZE];
        let Err(at) = entries.binary_search_by_key(&id, |entry| entry.id) else {
            return false;
        };
        entries.insert(at, Entry { id, amount, due });
        self.deadlines.push(Reverse(Deadline {
            frame: due,
            cell: index,
            id,
        }));
        self.active += 1;
        true
    }

    pub(super) fn amount(&self, cell: CellCoord, id: TileResourceId) -> Option<i64> {
        self.entry(self.index(cell)?, id).map(|entry| entry.amount)
    }

    pub(super) fn set_amount(&mut self, cell: CellCoord, id: TileResourceId, amount: i64) {
        let index = self.index(cell).expect("prepared resource cell");
        self.entry_mut(index, id)
            .expect("prepared resource entry")
            .amount = amount;
    }

    pub(super) fn hash(&self, hash: &mut Fnv) {
        hash.u64(self.active as u64);
        for (page_index, page) in self.pages.iter().enumerate() {
            if let Some(page) = page {
                for (offset, entries) in page.cells.iter().enumerate() {
                    for entry in entries {
                        hash.u64((page_index * PAGE_SIZE + offset) as u64);
                        hash.u32(entry.id.0);
                        hash.i64(entry.amount);
                        hash.u64(entry.due);
                    }
                }
            }
        }
    }
}

impl Sim {
    /// Current quantity at a populated resource cell.
    pub fn tile_resource(&self, cell: CellCoord, id: TileResourceId) -> Option<i64> {
        self.tile_resources.amount(cell, id)
    }

    /// Visit the bounded set of populated resource entries in canonical order.
    /// This exposes current state without adding simulation or hash state.
    pub fn visit_tile_resources(&self, mut visit: impl FnMut(TileResourceView)) {
        for (page_index, page) in self.tile_resources.pages.iter().enumerate() {
            let Some(page) = page else { continue };
            for (offset, entries) in page.cells.iter().enumerate() {
                if entries.is_empty() {
                    continue;
                }
                let cell = self.tile_resources.cell(page_index * PAGE_SIZE + offset);
                for entry in entries {
                    visit(TileResourceView {
                        cell,
                        resource: entry.id,
                        amount: entry.amount,
                        capacity: self.rules.tile_resources[entry.id.0 as usize].capacity,
                    });
                }
            }
        }
    }

    /// Whether due work was deferred by the resource budget this frame.
    pub fn tile_resource_diagnostic(&self) -> Option<TileResourceDiagnostic> {
        self.tile_resources.diagnostic
    }

    pub(super) fn advance_tile_resources<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        let mut candidates = std::mem::take(&mut self.tile_resources.candidates);
        let mut spatial_work = RESOURCE_SPATIAL_WORK_PER_FRAME;
        self.tile_resources.diagnostic = None;
        for _ in 0..RESOURCES_PER_FRAME {
            let Some(Reverse(node)) = self.tile_resources.deadlines.peek().copied() else {
                break;
            };
            if node.frame > self.frame {
                break;
            }
            let def = &self.rules.tile_resources[node.id.0 as usize];
            let cell = self.tile_resources.cell(node.cell);
            if def.pulse.is_some()
                && !*frame_fused
                && self
                    .spatial
                    .ground_in_cell(cell, &mut spatial_work, &mut candidates)
                    .is_err()
            {
                self.tile_resources.diagnostic = Some(TileResourceDiagnostic { frame: self.frame });
                break;
            }

            self.tile_resources.deadlines.pop();
            let capacity = def.capacity;
            let growth = def.growth;
            let spread = def.spread;
            let pulse = def.pulse;
            let due = self.frame.saturating_add(def.interval);
            let entry = self.tile_resources.entry_mut(node.cell, node.id).unwrap();
            entry.amount = entry.amount.saturating_add(growth).min(capacity);
            entry.due = due;
            self.tile_resources
                .deadlines
                .push(Reverse(Deadline { frame: due, ..node }));

            if spread > 0 && self.tile_resources.active < MAX_ACTIVE_TILE_RESOURCES {
                for (dx, dy) in [(0_i32, -1_i32), (-1, 0), (1, 0), (0, 1)] {
                    let (Some(x), Some(y)) = (cell.x.checked_add(dx), cell.y.checked_add(dy))
                    else {
                        continue;
                    };
                    let adjacent = CellCoord { x, y };
                    if self
                        .map
                        .as_ref()
                        .and_then(|map| map.cell(adjacent))
                        .is_none_or(|cell| cell.blocked)
                        || self.tile_resources.amount(adjacent, node.id).is_some()
                    {
                        continue;
                    }
                    let amount = self
                        .tile_resources
                        .amount(cell, node.id)
                        .unwrap()
                        .min(spread);
                    if amount > 0 && self.tile_resources.insert(adjacent, node.id, amount, due) {
                        let remaining = self.tile_resources.amount(cell, node.id).unwrap() - amount;
                        self.tile_resources.set_amount(cell, node.id, remaining);
                    }
                    break;
                }
            }

            if let Some(signal) = pulse {
                for &target in &candidates {
                    if *frame_fused {
                        break;
                    }
                    if self.spatial_pose_slot(target).is_some_and(|pose| {
                        spatial::is_base_ground(pose) && pose.position.cell_floor() == cell
                    }) {
                        self.dispatch_tile_signal::<TRACE>(
                            target,
                            None,
                            None,
                            signal,
                            frame_derived,
                            frame_fused,
                        );
                    }
                }
            }
            candidates.clear();
        }
        if self
            .tile_resources
            .deadlines
            .peek()
            .is_some_and(|node| node.0.frame <= self.frame)
        {
            self.tile_resources.diagnostic = Some(TileResourceDiagnostic { frame: self.frame });
        }
        candidates.clear();
        self.tile_resources.candidates = candidates;
    }
}
