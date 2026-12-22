// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Gather, TaskSource};
use crate::{CellCoord, hash::Fnv};

impl Gather {
    pub(crate) fn hash(&self, hash: &mut Fnv) {
        let count = self.tasks.iter().flatten().count();
        hash.u64(count as u64);
        for task in self.tasks.iter().flatten() {
            hash.u32(task.owner.slot);
            hash.u32(task.owner.generation);
            hash.u32(task.house.0);
            match task.source {
                TaskSource::Resource(resource) => {
                    hash.u8(0);
                    hash.u32(resource.0);
                }
                TaskSource::Entity => hash.u8(1),
            }
            hash.u8(u8::from(task.returning));
            hash_cell(hash, task.mine);
            hash_cell(hash, task.excluded);
            if let Some(depot) = task.depot {
                hash.u8(1);
                hash.u32(depot.slot);
                hash.u32(depot.generation);
            } else {
                hash.u8(0);
            }
            hash_cell(hash, task.destination);
            hash_cell(hash, task.issued);
            hash_cell(hash, task.depot_anchor);
            if let Some(template) = task.depot_template {
                hash.u8(1);
                hash.u32(template.0);
            } else {
                hash.u8(0);
            }
            if let Some(depot) = task.failed_depot {
                hash.u8(1);
                hash.u32(depot.slot);
                hash.u32(depot.generation);
            } else {
                hash.u8(0);
            }
            hash_cell(hash, task.failed_destination);
            hash.u8(u8::from(task.prefer_other_depot));
            hash_cell(hash, Some(task.last_cell));
            hash.u64(task.last_progress_position.0 as u64);
            hash.u64(task.last_progress_position.1 as u64);
            hash.u64(task.progress_frame);
            hash.u8(u8::from(task.service_since.is_some()));
            if let Some(start) = task.service_since {
                hash.u64(start);
            }
            hash_cell(hash, Some(task.search_origin));
            hash.u64(task.cursor as u64);
            hash.u64(task.subcursor as u64);
            if let Some((dist, cell, owner)) = task.best {
                hash.u8(1);
                hash.u64(dist);
                hash_cell(hash, Some(cell));
                hash.u32(owner.slot);
                hash.u32(owner.generation);
                hash_cell(hash, task.best_anchor);
                if let Some(template) = task.best_template {
                    hash.u8(1);
                    hash.u32(template.0);
                } else {
                    hash.u8(0);
                }
            } else {
                hash.u8(0);
            }
            hash.u64(self.deadlines.get(task.owner).expect("task deadline").due);
        }
    }
}
fn hash_cell(hash: &mut Fnv, cell: Option<CellCoord>) {
    if let Some(cell) = cell {
        hash.u8(1);
        hash.u32(cell.x as u32);
        hash.u32(cell.y as u32);
    } else {
        hash.u8(0);
    }
}
