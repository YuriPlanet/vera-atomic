// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse per-cell quantities with deterministic, bounded deadline processing.

use super::{hash::Fnv, sparse_cell::SparseCellGrid, *};
use engine_schema::TileResourceId;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub const MAX_ACTIVE_TILE_RESOURCES: usize = 65_536;
const RESOURCES_PER_FRAME: usize = 4096;
const RESOURCE_SPATIAL_WORK_PER_FRAME: usize = 65_536;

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

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
struct Deadline {
    frame: u64,
    cell: usize,
    id: TileResourceId,
}

pub(super) struct TileResources {
    cells: SparseCellGrid<Entry>,
    deadlines: BinaryHeap<Reverse<Deadline>>,
    candidates: Vec<SlotHandle>,
    diagnostic: Option<TileResourceDiagnostic>,
}

pub(super) enum TileResourceInitError {
    Rule(TileResourceId),
    Replacement { index: usize, problem: SceneProblem },
    Resource { index: usize, problem: SceneProblem },
}

impl TileResources {
    pub(super) fn prepare(
        map: Option<&StaticMap>,
        rules: &Rules,
        scene: Option<&InitialScene>,
    ) -> Result<Self, TileResourceInitError> {
        let mut replaced = if scene.is_some_and(|scene| !scene.replace_resource_cells.is_empty()) {
            vec![false; rules.tile_resources.len()]
        } else {
            Vec::new()
        };
        if let Some(scene) = scene {
            for (index, id) in scene.replace_resource_cells.iter().copied().enumerate() {
                let Some(flag) = replaced.get_mut(id.0 as usize) else {
                    return Err(TileResourceInitError::Replacement {
                        index,
                        problem: SceneProblem::InvalidResource(id),
                    });
                };
                if *flag {
                    return Err(TileResourceInitError::Replacement {
                        index,
                        problem: SceneProblem::DuplicateReplacement(id),
                    });
                }
                *flag = true;
            }
        }
        let mut result = Self {
            cells: SparseCellGrid::new(map.and_then(StaticMap::bounds)),
            deadlines: BinaryHeap::new(),
            candidates: Vec::new(),
            diagnostic: None,
        };
        for (id, def) in rules.tile_resources.iter().enumerate() {
            let id = TileResourceId(id as u32);
            if map.is_none() {
                return Err(TileResourceInitError::Rule(id));
            }
            if replaced.get(id.0 as usize).copied().unwrap_or(false) {
                continue;
            }
            for &(x, y, amount) in &def.cells {
                let cell = CellCoord { x, y };
                if map.and_then(|map| map.cell(cell)).is_none()
                    || !result.insert(cell, id, amount, def.interval)
                {
                    return Err(TileResourceInitError::Rule(id));
                }
            }
        }
        if let Some(scene) = scene {
            for (index, resource) in scene.resources.iter().enumerate() {
                let reject = |problem| TileResourceInitError::Resource { index, problem };
                let Some(def) = rules.tile_resources.get(resource.resource.0 as usize) else {
                    return Err(reject(SceneProblem::InvalidResource(resource.resource)));
                };
                if map.and_then(|map| map.cell(resource.cell)).is_none() {
                    return Err(reject(SceneProblem::InvalidCell(resource.cell)));
                }
                if resource.amount < 0 || resource.amount > def.capacity {
                    return Err(reject(SceneProblem::InvalidResourceAmount(
                        resource.resource,
                        resource.amount,
                    )));
                }
                if result.amount(resource.cell, resource.resource).is_some() {
                    return Err(reject(SceneProblem::DuplicateResource(
                        resource.resource,
                        resource.cell,
                    )));
                }
                if !result.insert(
                    resource.cell,
                    resource.resource,
                    resource.amount,
                    def.interval,
                ) {
                    return Err(reject(SceneProblem::ResourceCapacity));
                }
            }
        }
        Ok(result)
    }

    fn insert(&mut self, cell: CellCoord, id: TileResourceId, amount: i64, due: u64) -> bool {
        let Some(index) = self.cells.index(cell) else {
            return false;
        };
        if self.cells.len() == MAX_ACTIVE_TILE_RESOURCES {
            return false;
        }
        let (_, inserted) = self.cells.get_or_insert_with(
            index,
            id,
            |entry| entry.id,
            || Entry { id, amount, due },
        );
        if !inserted {
            return false;
        }
        self.deadlines.push(Reverse(Deadline {
            frame: due,
            cell: index,
            id,
        }));
        true
    }

    pub(super) fn amount(&self, cell: CellCoord, id: TileResourceId) -> Option<i64> {
        self.cells
            .get(self.cells.index(cell)?, id, |entry| entry.id)
            .map(|entry| entry.amount)
    }

    pub(super) fn set_amount(&mut self, cell: CellCoord, id: TileResourceId, amount: i64) {
        let index = self.cells.index(cell).expect("prepared resource cell");
        self.cells
            .get_mut(index, id, |entry| entry.id)
            .expect("prepared resource entry")
            .amount = amount;
    }

    pub(super) fn hash(&self, hash: &mut Fnv) {
        hash.u64(self.cells.len() as u64);
        for (index, entries) in self.cells.iter() {
            for entry in entries {
                hash.u64(index as u64);
                hash.u32(entry.id.0);
                hash.i64(entry.amount);
                hash.u64(entry.due);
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
        for (index, entries) in self.tile_resources.cells.iter() {
            let cell = self.tile_resources.cells.cell(index);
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
            let cell = self.tile_resources.cells.cell(node.cell);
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
            let land_types = def.land_types;
            let allowed = self
                .map
                .as_ref()
                .and_then(|map| map.cell(cell))
                .is_some_and(|terrain| land_types.contains_code(terrain.land_type));
            let pulse = def.pulse;
            let due = self.frame.saturating_add(def.interval);
            let entry = self
                .tile_resources
                .cells
                .get_mut(node.cell, node.id, |entry| entry.id)
                .unwrap();
            if allowed {
                entry.amount = entry.amount.saturating_add(growth).min(capacity);
            }
            entry.due = due;
            self.tile_resources
                .deadlines
                .push(Reverse(Deadline { frame: due, ..node }));

            if allowed && spread > 0 && self.tile_resources.cells.len() < MAX_ACTIVE_TILE_RESOURCES
            {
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
                        .is_none_or(|cell| {
                            cell.blocked || !land_types.contains_code(cell.land_type)
                        })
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
