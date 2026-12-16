// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Immutable voxel, column and VPL data. The address is only used while a
//! Weak keeps that allocation's identity alive, including across hot reloads.
//! Capacity is fixed. An exhausted arena is recycled between submissions,
//! never over a pending dispatch.
use crate::visuals::voxel::{Model, plan::Part};
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
};

// One cell or projected column uses eight bytes. A million samples leaves
// room for both representations of the tested collection and its VPL tables.
pub(super) const BYTES: u64 = 8 * 1024 * 1024;
const MAX_ENTRIES: usize = 4096;

#[derive(Clone, Copy)]
pub(super) struct Samples {
    pub offset: u32,
    pub count: u32,
}

struct Entry<T: ?Sized> {
    _owner: Weak<T>,
    offset: u32,
}

#[derive(Default)]
pub(super) struct Arena {
    geometry: HashMap<(usize, usize, bool), Entry<Model>>,
    lighting: HashMap<usize, Entry<[u8]>>,
    next: u32,
    full: bool,
}

impl Arena {
    fn reserve(&mut self, words: u32) -> Option<u32> {
        if self.geometry.len() + self.lighting.len() >= MAX_ENTRIES
            || u64::from(self.next) + u64::from(words) > BYTES / 4
        {
            self.full = true;
            return None;
        }
        let first = self.next;
        self.next += words;
        Some(first)
    }

    pub(super) fn recycle(&mut self) {
        if self.full {
            self.geometry.clear();
            self.lighting.clear();
            self.next = 0;
            self.full = false;
        }
    }

    pub(super) fn samples(
        &mut self,
        queue: &wgpu::Queue,
        buffer: &wgpu::Buffer,
        model: &Arc<Model>,
        part: &Part,
    ) -> Option<Samples> {
        let key = (Arc::as_ptr(model) as usize, part.index, part.columns);
        let cells = model.cells(part)?;
        let count = cells.len() as u32;
        if let Some(entry) = self.geometry.get(&key) {
            return Some(Samples {
                offset: entry.offset,
                count,
            });
        }
        let offset = self.reserve(count * 2)?;
        if count > 0 {
            let words = cells.packed();
            queue.write_buffer(buffer, u64::from(offset) * 4, bytemuck::cast_slice(&words));
        }
        self.geometry.insert(
            key,
            Entry {
                _owner: Arc::downgrade(model),
                offset,
            },
        );
        Some(Samples { offset, count })
    }

    pub(super) fn vpl(
        &mut self,
        queue: &wgpu::Queue,
        buffer: &wgpu::Buffer,
        tables: &Arc<[u8]>,
    ) -> Option<u32> {
        let key = tables.as_ptr() as usize;
        if let Some(entry) = self.lighting.get(&key) {
            return Some(entry.offset);
        }
        let offset = self.reserve((tables.len() / 4) as u32)?;
        queue.write_buffer(buffer, u64::from(offset) * 4, tables);
        self.lighting.insert(
            key,
            Entry {
                _owner: Arc::downgrade(tables),
                offset,
            },
        );
        Some(offset)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_arena_does_not_reuse_pending_addresses() {
        let mut arena = Arena::default();
        let capacity = (BYTES / 4) as u32;
        assert_eq!(arena.reserve(2), Some(0));
        arena.recycle();
        assert_eq!(arena.reserve(capacity - 2), Some(2));
        assert!(arena.reserve(u32::MAX).is_none());
        assert!(arena.reserve(1).is_none());
        arena.recycle();
        assert_eq!(arena.reserve(capacity), Some(0));
    }
}
