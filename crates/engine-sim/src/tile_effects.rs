// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Sparse, deadline-indexed per-cell effects. One heap entry exists per effect.
use super::{hash::Fnv, *};
use engine_map::CellBounds;
use engine_schema::TileEffectId;

pub const TILE_EFFECTS_PER_FRAME: usize = 4096;
pub const TILE_PLACEMENTS_PER_FRAME: usize = 16_384;
pub const MAX_ACTIVE_TILE_EFFECTS: usize = 65_536;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileEffectDiagnostic {
    pub frame: u64,
}
#[derive(Clone, Copy)]
struct Entry {
    id: TileEffectId,
    expires: u64,
    next: u64,
    heap_index: usize,
    source: Option<SlotHandle>,
}
struct Page {
    cells: [Vec<Entry>; 256],
    active: usize,
}
#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
struct Deadline {
    frame: u64,
    cell: usize,
    id: TileEffectId,
}
pub(super) struct TileEffects {
    bounds: Option<CellBounds>,
    pages: Vec<Option<Box<Page>>>,
    heap: Vec<Deadline>,
    active: usize,
    diagnostic: Option<TileEffectDiagnostic>,
}
impl TileEffects {
    pub(super) fn new(map: Option<&StaticMap>) -> Self {
        let bounds = map.and_then(StaticMap::bounds);
        Self {
            bounds,
            pages: Vec::new(),
            heap: Vec::new(),
            active: 0,
            diagnostic: None,
        }
    }
    fn index(&self, cell: CellCoord) -> Option<usize> {
        Some(self.bounds?.index(cell)?.as_usize())
    }
    pub(super) fn new_pair(
        &self,
        cell: CellCoord,
        id: TileEffectId,
    ) -> Option<(usize, TileEffectId)> {
        let index = self.index(cell)?;
        let present = self
            .pages
            .get(index / 256)
            .and_then(Option::as_ref)
            .is_some_and(|page| {
                page.cells[index % 256]
                    .binary_search_by_key(&id, |entry| entry.id)
                    .is_ok()
            });
        (!present).then_some((index, id))
    }
    fn cell(&self, index: usize) -> CellCoord {
        let b = self.bounds.unwrap();
        CellCoord {
            x: (i64::from(b.min().x) + (index % b.width()) as i64) as i32,
            y: (i64::from(b.min().y) + (index / b.width()) as i64) as i32,
        }
    }
    pub(super) fn apply(
        &mut self,
        cell: CellCoord,
        id: TileEffectId,
        source: Option<SlotHandle>,
        frame: u64,
        def: &engine_schema::TileEffectDef,
    ) {
        let Some(index) = self.index(cell) else {
            return;
        };
        let page = index / 256;
        if self.pages.len() <= page {
            self.pages.resize_with(page + 1, || None);
        }
        let page = self.pages[page].get_or_insert_with(|| {
            Box::new(Page {
                cells: std::array::from_fn(|_| Vec::new()),
                active: 0,
            })
        });
        let entries = &mut page.cells[index % 256];
        let expires = frame.saturating_add(def.duration as u64);
        match entries.binary_search_by_key(&id, |entry| entry.id) {
            Ok(i) => {
                let entry = &mut entries[i];
                if frame >= entry.expires {
                    entry.next = frame.saturating_add(def.interval as u64);
                    entry.source = source;
                } else {
                    entry.source = match (entry.source, source) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        (a, b) => a.or(b),
                    };
                }
                entry.expires = entry.expires.max(expires);
                let heap_index = entry.heap_index;
                let wake = entry.expires.min(entry.next);
                self.reschedule(heap_index, wake);
            }
            Err(i) => {
                let next = frame.saturating_add(def.interval as u64);
                let heap_index = self.heap.len();
                entries.insert(
                    i,
                    Entry {
                        id,
                        expires,
                        next,
                        heap_index,
                        source,
                    },
                );
                self.heap.push(Deadline {
                    frame: expires.min(next),
                    cell: index,
                    id,
                });
                self.active += 1;
                page.active += 1;
                self.sift_up(heap_index);
            }
        }
    }
    fn entry(&self, node: Deadline) -> Entry {
        let entries = &self.pages[node.cell / 256].as_ref().unwrap().cells[node.cell % 256];
        entries[entries
            .binary_search_by_key(&node.id, |entry| entry.id)
            .unwrap()]
    }
    fn entry_mut(&mut self, node: Deadline) -> &mut Entry {
        let entries = &mut self.pages[node.cell / 256].as_mut().unwrap().cells[node.cell % 256];
        let i = entries
            .binary_search_by_key(&node.id, |entry| entry.id)
            .unwrap();
        &mut entries[i]
    }
    fn swap_deadlines(&mut self, first: usize, second: usize) {
        self.heap.swap(first, second);
        self.entry_mut(self.heap[first]).heap_index = first;
        self.entry_mut(self.heap[second]).heap_index = second;
    }
    fn sift_up(&mut self, mut index: usize) {
        while index > 0 {
            let parent = (index - 1) / 2;
            if self.heap[parent] <= self.heap[index] {
                break;
            }
            self.swap_deadlines(index, parent);
            index = parent;
        }
    }
    fn sift_down(&mut self, mut index: usize) {
        loop {
            let left = index * 2 + 1;
            if left >= self.heap.len() {
                break;
            }
            let right = left + 1;
            let child = if right < self.heap.len() && self.heap[right] < self.heap[left] {
                right
            } else {
                left
            };
            if self.heap[index] <= self.heap[child] {
                break;
            }
            self.swap_deadlines(index, child);
            index = child;
        }
    }
    fn reschedule(&mut self, index: usize, frame: u64) {
        let previous = std::mem::replace(&mut self.heap[index].frame, frame);
        match frame.cmp(&previous) {
            std::cmp::Ordering::Less => self.sift_up(index),
            std::cmp::Ordering::Equal => {}
            std::cmp::Ordering::Greater => self.sift_down(index),
        }
    }
    fn remove_due(&mut self) {
        let node = self.heap.swap_remove(0);
        if let Some(&first) = self.heap.first() {
            self.entry_mut(first).heap_index = 0;
            self.sift_down(0);
        }
        let page = self.pages[node.cell / 256].as_mut().unwrap();
        let entries = &mut page.cells[node.cell % 256];
        let i = entries
            .binary_search_by_key(&node.id, |entry| entry.id)
            .unwrap();
        entries.remove(i);
        self.active -= 1;
        page.active -= 1;
        if page.active == 0 {
            self.pages[node.cell / 256] = None;
        }
    }
    pub(super) fn clear_diagnostic(&mut self) {
        self.diagnostic = None;
    }
    pub(super) fn hash(&self, h: &mut Fnv) {
        h.u64(self.active as u64);
        for (page_index, page) in self.pages.iter().enumerate() {
            if let Some(page) = page {
                for (offset, entries) in page.cells.iter().enumerate() {
                    for entry in entries {
                        h.u64((page_index * 256 + offset) as u64);
                        h.u32(entry.id.0);
                        h.u64(entry.expires);
                        h.u64(entry.next);
                        h.u64(self.heap[entry.heap_index].frame);
                        if let Some(source) = entry.source {
                            h.u8(1);
                            h.u32(source.slot);
                            h.u32(source.generation);
                        } else {
                            h.u8(0);
                        }
                    }
                }
            }
        }
    }
}
impl Sim {
    /// Number of active cell/type pairs; no state is retained for untouched cells.
    pub fn active_tile_effects(&self) -> usize {
        self.tile_effects.active
    }
    /// Budget overflow from the most recently attempted frame, if any.
    pub fn tile_effect_diagnostic(&self) -> Option<TileEffectDiagnostic> {
        self.tile_effects.diagnostic
    }
    pub(super) fn advance_tile_effects(
        &mut self,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        for _ in 0..TILE_EFFECTS_PER_FRAME {
            let Some(node) = self.tile_effects.heap.first().copied() else {
                return;
            };
            if node.frame > self.frame {
                return;
            }
            let mut entry = self.tile_effects.entry(node);
            if self.frame >= entry.expires {
                self.tile_effects.remove_due();
                continue;
            }
            let pulse = if self.frame >= entry.next {
                let def = &self.rules.tile_effects[entry.id.0 as usize];
                let cell = self.tile_effects.cell(node.cell);
                entry.next = self.frame.saturating_add(def.interval as u64);
                self.movement
                    .occupant(cell)
                    .filter(|&target| {
                        self.position_slot(target)
                            .is_some_and(|pos| pos.cell_floor() == cell)
                    })
                    .map(|target| (target, def.signal))
            } else {
                None
            };
            *self.tile_effects.entry_mut(node) = entry;
            self.tile_effects
                .reschedule(0, entry.next.min(entry.expires));
            if let Some((target, signal)) = pulse
                && !*frame_fused
            {
                self.dispatch_tile_signal(target, entry.source, signal, frame_derived, frame_fused);
            }
        }
        if self
            .tile_effects
            .heap
            .first()
            .is_some_and(|node| node.frame <= self.frame)
        {
            self.tile_effects.diagnostic = Some(TileEffectDiagnostic { frame: self.frame });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::TerrainCell;
    #[test]
    fn repeated_refresh_keeps_one_deadline_and_releases_the_page() {
        let map = StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
        .unwrap();
        let mut fields = TileEffects::new(Some(&map));
        let def = engine_schema::TileEffectDef {
            duration: 10,
            interval: 2,
            signal: EventId(0),
        };
        for frame in 0..1000 {
            fields.apply(CellCoord { x: 0, y: 0 }, TileEffectId(0), None, frame, &def);
        }
        assert_eq!(fields.active, 1);
        assert_eq!(fields.heap.len(), 1);
        fields.remove_due();
        assert_eq!(fields.active, 0);
        assert!(fields.pages[0].is_none());
    }
}
