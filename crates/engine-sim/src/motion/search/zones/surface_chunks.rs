// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Lazily repaired surface-local chunks and directed coarse reachability.
#[cfg(test)]
#[path = "surface_chunks_tests.rs"]
mod tests;
#[path = "surface_chunks/weighted.rs"]
mod weighted;
use super::{CACHE_CAPACITY, SearchFailure, SearchProfile, labels, mask};
use crate::search::surface::{available, can_cross_surface};
use engine_map::{CellBounds, CellCoord, StaticMap, SurfaceId, SurfaceNode};
pub(crate) use weighted::FrozenSurfaceGraph;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
struct Key {
    surface: SurfaceId,
    chunk: usize,
}
struct Chunk {
    key: Key,
    labels: [u8; labels::CELLS],
    dirty: bool,
}
struct Layer {
    roots: Vec<u32>,
}
struct Entry {
    bounds: CellBounds,
    columns: usize,
    surfaces: u8,
    mask: u16,
    clearance: u8,
    corner_mode: engine_schema::CornerMode,
    // Layer and chunk directories are both sparse 64-entry pages. Only
    // touched surfaces and chunks allocate pages.
    layer_roots: Vec<u32>,
    layer_pages: Vec<[u32; 64]>,
    layers: Vec<Layer>,
    chunk_pages: Vec<[u32; 64]>,
    touched_layers: Vec<(SurfaceId, usize)>,
    chunks: Vec<Chunk>,
}

#[derive(Default)]
pub(super) struct SurfaceChunkCache {
    entries: Vec<Entry>,
    next: usize,
    seen: Vec<(u32, u64)>,
    generation: u32,
    queue: Vec<(usize, u8)>,
}

fn point(bounds: CellBounds, columns: usize, key: Key, offset: usize) -> SurfaceNode {
    let x = (key.chunk % columns) * labels::SIDE + offset % labels::SIDE;
    let y = (key.chunk / columns) * labels::SIDE + offset / labels::SIDE;
    SurfaceNode {
        surface: key.surface,
        cell: CellCoord {
            x: (i64::from(bounds.min().x) + x as i64) as i32,
            y: (i64::from(bounds.min().y) + y as i64) as i32,
        },
    }
}

impl Entry {
    fn locate(&self, node: SurfaceNode) -> Option<(Key, usize)> {
        self.bounds.index(node.cell)?;
        let x = (i64::from(node.cell.x) - i64::from(self.bounds.min().x)) as usize;
        let y = (i64::from(node.cell.y) - i64::from(self.bounds.min().y)) as usize;
        Some((
            Key {
                surface: node.surface,
                chunk: y / labels::SIDE * self.columns + x / labels::SIDE,
            },
            y % labels::SIDE * labels::SIDE + x % labels::SIDE,
        ))
    }
    fn lookup(&self, layer: usize, chunk: usize) -> Option<usize> {
        let page = *self.layer_roots.get(layer / 64)?;
        if page == 0 {
            return None;
        }
        let layer_slot = self.layer_pages[page as usize - 1][layer % 64];
        if layer_slot == 0 {
            return None;
        }
        let chunk_page = *self.layers[layer_slot as usize - 1].roots.get(chunk / 64)?;
        if chunk_page == 0 {
            return None;
        }
        let slot = self.chunk_pages[chunk_page as usize - 1][chunk % 64];
        (slot != 0).then(|| slot as usize - 1)
    }
    fn chunk(&mut self, map: &StaticMap, key: Key) -> usize {
        let layer = map
            .surface_layer_index(key.surface)
            .expect("existing surface");
        if let Some(index) = self.lookup(layer, key.chunk) {
            return index;
        }
        let root = layer / 64;
        if self.layer_roots[root] == 0 {
            self.layer_pages.push([0; 64]);
            self.layer_roots[root] = self.layer_pages.len() as u32;
        }
        let page = self.layer_roots[root] as usize - 1;
        let offset = layer % 64;
        if self.layer_pages[page][offset] == 0 {
            let count = self.columns * self.bounds.height().div_ceil(labels::SIDE);
            self.layers.push(Layer {
                roots: vec![0; count.div_ceil(64)],
            });
            self.layer_pages[page][offset] = self.layers.len() as u32;
            let at = self
                .touched_layers
                .binary_search_by_key(&key.surface, |entry| entry.0)
                .unwrap_or_else(|at| at);
            self.touched_layers.insert(at, (key.surface, layer));
        }
        let layer_slot = self.layer_pages[page][offset] as usize - 1;
        let root = key.chunk / 64;
        if self.layers[layer_slot].roots[root] == 0 {
            self.chunk_pages.push([0; 64]);
            self.layers[layer_slot].roots[root] = self.chunk_pages.len() as u32;
        }
        let page = self.layers[layer_slot].roots[root] as usize - 1;
        let index = self.chunks.len();
        self.chunks.push(Chunk {
            key,
            labels: [0; labels::CELLS],
            dirty: true,
        });
        self.chunk_pages[page][key.chunk % 64] = index as u32 + 1;
        index
    }
    fn prepare(
        &mut self,
        map: &StaticMap,
        key: Key,
        profile: &SearchProfile<'_>,
        enabled: &impl Fn(SurfaceNode) -> bool,
        remaining: &mut usize,
        built_chunks: &mut usize,
    ) -> Result<usize, SearchFailure> {
        let index = self.chunk(map, key);
        if self.chunks[index].dirty {
            let diagonal = profile.corner_mode != engine_schema::CornerMode::Strict;
            let work = if diagonal {
                labels::BUILD_DIAGONAL_WORK
            } else {
                labels::BUILD_CARDINAL_WORK
            };
            *remaining = remaining.checked_sub(work).ok_or(SearchFailure::Budget)?;
            let node = |offset| point(self.bounds, self.columns, key, offset);
            let result = labels::build(
                diagonal,
                |offset| available(map, node(offset), profile, enabled),
                |from, to| can_cross_surface(map, node(from), node(to), profile, enabled),
            );
            self.chunks[index].labels = result;
            self.chunks[index].dirty = false;
            *built_chunks += 1;
        }
        Ok(index)
    }
}

impl SurfaceChunkCache {
    pub(super) fn mark_dirty(&mut self, node: SurfaceNode) {
        for entry in &mut self.entries {
            let Some((key, _)) = entry.locate(node) else {
                continue;
            };
            if let Ok(at) = entry
                .touched_layers
                .binary_search_by_key(&key.surface, |item| item.0)
                && let Some(index) = entry.lookup(entry.touched_layers[at].1, key.chunk)
            {
                entry.chunks[index].dirty = true;
            }
        }
    }
    fn entry(&mut self, map: &StaticMap, bounds: CellBounds, profile: &SearchProfile<'_>) -> usize {
        let key = mask(profile);
        if let Some(index) = self.entries.iter().position(|entry| {
            entry.bounds == bounds
                && entry.surfaces == profile.surfaces
                && entry.mask == key
                && entry.clearance == profile.nav_clearance
                && entry.corner_mode == profile.corner_mode
        }) {
            return index;
        }
        let entry = Entry {
            bounds,
            columns: bounds.width().div_ceil(labels::SIDE),
            surfaces: profile.surfaces,
            mask: key,
            clearance: profile.nav_clearance,
            corner_mode: profile.corner_mode,
            layer_roots: vec![0; map.surface_layer_count().div_ceil(64)],
            layer_pages: Vec::new(),
            layers: Vec::new(),
            chunk_pages: Vec::new(),
            touched_layers: Vec::new(),
            chunks: Vec::new(),
        };
        if self.entries.len() < CACHE_CAPACITY {
            self.entries.push(entry);
            self.entries.len() - 1
        } else {
            let index = self.next;
            self.entries[index] = entry;
            self.next = (self.next + 1) % CACHE_CAPACITY;
            index
        }
    }
    pub(super) fn hash(&self, h: &mut crate::hash::Fnv) {
        if self.entries.is_empty() {
            return;
        }
        h.u64(self.entries.len() as u64);
        h.u64(self.next as u64);
        for entry in &self.entries {
            h.u8(entry.surfaces);
            h.u32(u32::from(entry.mask));
            h.u8(entry.clearance);
            h.u8(entry.corner_mode as u8);
            h.u64(entry.chunks.len() as u64);
            for chunk in &entry.chunks {
                h.u32(u32::from(chunk.key.surface.0));
                h.u64(chunk.key.chunk as u64);
                h.u8(u8::from(chunk.dirty));
                for label in chunk.labels {
                    h.u8(label);
                }
            }
        }
    }
    /// Returns a conservative answer. Link entry headings are intentionally
    /// ignored here; the fine graph enforces them. Exhaustion is unknown.
    pub(super) fn reachable(
        &mut self,
        map: &StaticMap,
        (start, target): (SurfaceNode, SurfaceNode),
        profile: &SearchProfile<'_>,
        enabled: impl Fn(SurfaceNode) -> bool,
        remaining: &mut usize,
        built_chunks: &mut usize,
    ) -> Result<bool, SearchFailure> {
        let bounds = map.bounds().ok_or(SearchFailure::NoPath)?;
        if !available(map, start, profile, &enabled) || !available(map, target, profile, &enabled) {
            return Ok(false);
        }
        let index = self.entry(map, bounds, profile);
        let entry = &mut self.entries[index];
        let (key, offset) = entry.locate(start).ok_or(SearchFailure::NoPath)?;
        if entry.locate(target).is_none() {
            return Ok(false);
        }
        let first = entry.prepare(map, key, profile, &enabled, remaining, built_chunks)?;
        let label = entry.chunks[first].labels[offset];
        if label == 0 {
            return Ok(false);
        }
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.seen.fill((0, 0));
            self.generation = 1;
        }
        self.queue.clear();
        self.seen.resize(entry.chunks.len(), (0, 0));
        self.seen[first] = (self.generation, 1_u64 << (label - 1));
        self.queue.push((first, label));
        let mut head = 0;
        while head < self.queue.len() {
            let (chunk, label) = self.queue[head];
            let key = entry.chunks[chunk].key;
            for offset in 0..labels::CELLS {
                *remaining = remaining.checked_sub(1).ok_or(SearchFailure::Budget)?;
                if entry.chunks[chunk].labels[offset] != label {
                    continue;
                }
                let from = point(bounds, entry.columns, key, offset);
                if from == target {
                    return Ok(true);
                }
                let neighbors = if profile.corner_mode != engine_schema::CornerMode::Strict {
                    &super::NEIGHBORS[..]
                } else {
                    &super::NEIGHBORS[..4]
                };
                for &(dx, dy) in neighbors {
                    *remaining = remaining.checked_sub(1).ok_or(SearchFailure::Budget)?;
                    let (Some(x), Some(y)) =
                        (from.cell.x.checked_add(dx), from.cell.y.checked_add(dy))
                    else {
                        continue;
                    };
                    let to = SurfaceNode {
                        cell: CellCoord { x, y },
                        ..from
                    };
                    let Some((next_key, next_offset)) = entry.locate(to) else {
                        continue;
                    };
                    if key == next_key || !can_cross_surface(map, from, to, profile, &enabled) {
                        continue;
                    }
                    let next =
                        entry.prepare(map, next_key, profile, &enabled, remaining, built_chunks)?;
                    enqueue(
                        &mut self.seen,
                        &mut self.queue,
                        self.generation,
                        next,
                        entry.chunks[next].labels[next_offset],
                    );
                }
                for link in map.surface_links(from) {
                    *remaining = remaining.checked_sub(1).ok_or(SearchFailure::Budget)?;
                    if !available(map, link.to, profile, &enabled) {
                        continue;
                    }
                    let Some((next_key, next_offset)) = entry.locate(link.to) else {
                        continue;
                    };
                    let next =
                        entry.prepare(map, next_key, profile, &enabled, remaining, built_chunks)?;
                    enqueue(
                        &mut self.seen,
                        &mut self.queue,
                        self.generation,
                        next,
                        entry.chunks[next].labels[next_offset],
                    );
                }
            }
            head += 1;
        }
        Ok(false)
    }
}

fn enqueue(
    seen: &mut Vec<(u32, u64)>,
    queue: &mut Vec<(usize, u8)>,
    generation: u32,
    chunk: usize,
    label: u8,
) {
    if label == 0 {
        return;
    }
    seen.resize(chunk.max(seen.len().saturating_sub(1)) + 1, (0, 0));
    let seen = &mut seen[chunk];
    if seen.0 != generation {
        *seen = (generation, 0);
    }
    let bit = 1_u64 << (label - 1);
    if seen.1 & bit == 0 {
        seen.1 |= bit;
        queue.push((chunk, label));
    }
}
