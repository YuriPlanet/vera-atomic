// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse per-cell quantities with deterministic, bounded deadline processing.

use super::{hash::Fnv, sparse_cell::SparseCellGrid, *};
use crate::slot_deadline::{DirectSlot, SlotDeadline, SlotDeadlineHeap};
use engine_schema::TileResourceId;

pub const MAX_ACTIVE_TILE_RESOURCES: usize = 65_536;
const RESOURCES_PER_FRAME: usize = 4096;
const RESOURCE_SPATIAL_WORK_PER_FRAME: usize = 65_536;

mod renewal;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileResourceDiagnostic {
    pub frame: u64,
}

/// Read-only resource presentation data for a populated cell.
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
    slot: ResourceSlot,
}

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
struct ResourceSlot(u32);

impl DirectSlot for ResourceSlot {
    fn slot(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
struct Deadline {
    frame: u64,
    cell: usize,
    id: TileResourceId,
    slot: ResourceSlot,
}

impl SlotDeadline for Deadline {
    type Owner = ResourceSlot;
    fn owner(self) -> ResourceSlot {
        self.slot
    }
}

fn deadline_key(node: Deadline) -> (u64, usize, TileResourceId) {
    (node.frame, node.cell, node.id)
}

pub(crate) struct TileResources {
    cells: SparseCellGrid<Entry>,
    deadlines: SlotDeadlineHeap<Deadline>,
    free_slots: Vec<ResourceSlot>,
    next_slot: u32,
    candidates: Vec<SlotHandle>,
    diagnostic: Option<TileResourceDiagnostic>,
}

pub(crate) enum TileResourceInitError {
    Rule(TileResourceId),
    Replacement { index: usize, problem: SceneProblem },
    Resource { index: usize, problem: SceneProblem },
}

impl TileResources {
    pub(crate) fn prepare(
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
            deadlines: SlotDeadlineHeap::default(),
            free_slots: Vec::new(),
            next_slot: 0,
            candidates: Vec::new(),
            diagnostic: None,
        };
        // Track authored keys separately: zero amounts have no live entry, but
        // must still participate in duplicate scene validation.
        let mut authored = Vec::new();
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
                authored.push((id, cell, None));
                if map.and_then(|map| map.cell(cell)).is_none()
                    || (amount > 0 && !result.insert(cell, id, amount, def.interval))
                {
                    return Err(TileResourceInitError::Rule(id));
                }
            }
        }
        if let Some(scene) = scene {
            authored.extend(
                scene
                    .resources
                    .iter()
                    .enumerate()
                    .map(|(index, resource)| (resource.resource, resource.cell, Some(index))),
            );
            authored.sort_unstable();
            let mut duplicates = vec![false; scene.resources.len()];
            for pair in authored.windows(2) {
                if (pair[0].0, pair[0].1) == (pair[1].0, pair[1].1)
                    && let Some(index) = pair[1].2
                {
                    duplicates[index] = true;
                }
            }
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
                if duplicates[index] {
                    return Err(reject(SceneProblem::DuplicateResource(
                        resource.resource,
                        resource.cell,
                    )));
                }
                if resource.amount > 0
                    && !result.insert(
                        resource.cell,
                        resource.resource,
                        resource.amount,
                        def.interval,
                    )
                {
                    return Err(reject(SceneProblem::ResourceCapacity));
                }
            }
        }
        Ok(result)
    }

    fn insert(&mut self, cell: CellCoord, id: TileResourceId, amount: i64, due: u64) -> bool {
        debug_assert!(amount > 0);
        let Some(index) = self.cells.index(cell) else {
            return false;
        };
        if self.cells.len() == MAX_ACTIVE_TILE_RESOURCES {
            return false;
        }
        if self.cells.get(index, id, |entry| entry.id).is_some() {
            return false;
        }
        let slot = self.free_slots.pop().unwrap_or_else(|| {
            let slot = ResourceSlot(self.next_slot);
            self.next_slot += 1;
            slot
        });
        let (_, inserted) = self.cells.get_or_insert_with(
            index,
            id,
            |entry| entry.id,
            || Entry {
                id,
                amount,
                due,
                slot,
            },
        );
        debug_assert!(inserted);
        self.deadlines.set_by(
            Deadline {
                frame: due,
                cell: index,
                id,
                slot,
            },
            deadline_key,
        );
        true
    }

    pub(crate) fn amount(&self, cell: CellCoord, id: TileResourceId) -> Option<i64> {
        self.cells
            .get(self.cells.index(cell)?, id, |entry| entry.id)
            .map(|entry| entry.amount)
    }

    pub(crate) fn len(&self) -> usize {
        self.cells.len()
    }

    pub(crate) fn visit_populated_window(
        &self,
        center: CellCoord,
        radius: u16,
        filter: Option<TileResourceId>,
        remaining: &mut usize,
        mut visit: impl FnMut(CellCoord) -> bool,
    ) -> Result<(), ()> {
        self.cells
            .window(center, radius, remaining, |cell, entries| {
                !filter.is_none_or(|id| entries.binary_search_by_key(&id, |e| e.id).is_ok())
                    || visit(cell)
            })
    }

    pub(crate) fn is_empty_cell(&self, cell: CellCoord) -> bool {
        self.cells
            .index(cell)
            .is_none_or(|index| self.cells.entries(index).is_empty())
    }

    pub(crate) fn set_amount(
        &mut self,
        cell: CellCoord,
        id: TileResourceId,
        amount: i64,
        due: u64,
    ) {
        let index = self.cells.index(cell).expect("prepared resource cell");
        if amount == 0 {
            if let Some(entry) = self.cells.remove(index, id, |entry| entry.id) {
                self.deadlines.remove_by(entry.slot, deadline_key);
                self.free_slots.push(entry.slot);
            }
        } else if let Some(entry) = self.cells.get_mut(index, id, |entry| entry.id) {
            entry.amount = amount;
        } else {
            assert!(
                self.insert(cell, id, amount, due),
                "preflighted resource insertion"
            );
        }
    }

    pub(crate) fn hash(&self, hash: &mut Fnv) {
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

    pub(crate) fn advance_tile_resources<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        let mut candidates = std::mem::take(&mut self.tile_resources.candidates);
        let mut spatial_work = RESOURCE_SPATIAL_WORK_PER_FRAME;
        self.tile_resources.diagnostic = None;
        self.renew_tile_resources();
        for _ in 0..RESOURCES_PER_FRAME {
            let Some(node) = self.tile_resources.deadlines.head() else {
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

            self.tile_resources
                .deadlines
                .remove_by(node.slot, deadline_key);
            let capacity = def.capacity;
            let growth = if def.growth_batch.is_none() {
                def.growth
            } else {
                0
            };
            let spread = if def.spread_batch.is_none() {
                def.spread
            } else {
                0
            };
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
                .set_by(Deadline { frame: due, ..node }, deadline_key);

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
                        self.tile_resources
                            .set_amount(cell, node.id, remaining, due);
                    }
                    break;
                }
            }

            if let Some(signal) = pulse {
                for &target in &candidates {
                    if self.scheduled_pickup(target, node.id) {
                        continue;
                    }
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
            .head()
            .is_some_and(|node| node.frame <= self.frame)
        {
            self.tile_resources.diagnostic = Some(TileResourceDiagnostic { frame: self.frame });
        }
        candidates.clear();
        self.tile_resources.candidates = candidates;
    }
}
