// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Incremental 8x8 local components and reusable reachability workspace.
#[cfg(test)]
#[path = "chunks_tests.rs"]
mod tests;

use super::{CACHE_CAPACITY, SearchFailure, SearchProfile, ZoneWork, mask};
use crate::SlotHandle;
use engine_map::{CellBounds, CellCoord, StaticMap};

const SIDE: usize = 8;
const CELLS: usize = SIDE * SIDE;
// Structural scan, terrain scan, and the applicable flood edges.
const BUILD_CARDINAL_WORK: usize = CELLS * 6;
const BUILD_DIAGONAL_WORK: usize = CELLS * 10;
// Reserve the complete 3x3 halo for every predecessor before enqueueing it.
const HALO_WORK: usize = 9;

#[derive(Clone)]
struct Chunk {
    labels: [u8; CELLS],
    blocked: u64,
    dirty: bool,
}
impl Default for Chunk {
    fn default() -> Self {
        Self {
            labels: [0; CELLS],
            blocked: 0,
            dirty: true,
        }
    }
}

struct Entry {
    bounds: CellBounds,
    columns: usize,
    surfaces: u8,
    mask: u16,
    corner_mode: engine_schema::CornerMode,
    chunks: Vec<Chunk>,
    clean_fingerprint: u64,
}

/// Complete reachable local components, reused between requests.
#[derive(Default)]
pub(crate) struct Corridor {
    bounds: Option<CellBounds>,
    columns: usize,
    labels: Vec<[u8; CELLS]>,
    visited: Vec<u64>,
    stamp: Vec<u32>,
    generation: u32,
}

/// Owned coarse mask for a worker; its bits include every reached component.
pub(crate) struct ChunkCorridor {
    bounds: CellBounds,
    columns: usize,
    words: Vec<u64>,
}
pub(crate) enum ComponentResult<'a> {
    Connected(ChunkCorridor),
    Disconnected(&'a Corridor),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ZoneQueryError {
    Budget,
    Busy,
    NoPath,
}
impl From<SearchFailure> for ZoneQueryError {
    fn from(value: SearchFailure) -> Self {
        match value {
            SearchFailure::Budget => Self::Budget,
            SearchFailure::NoPath => Self::NoPath,
        }
    }
}
#[derive(Clone, Copy)]
pub(crate) struct ZoneRequest {
    pub start: CellCoord,
    pub requested: CellCoord,
    pub resume: Option<(u64, SlotHandle, u64)>,
}
impl ChunkCorridor {
    pub(crate) fn contains(&self, cell: CellCoord) -> bool {
        if self.bounds.index(cell).is_none() {
            return false;
        }
        let x = (i64::from(cell.x) - i64::from(self.bounds.min().x)) as usize;
        let y = (i64::from(cell.y) - i64::from(self.bounds.min().y)) as usize;
        let chunk = (y / SIDE) * self.columns + x / SIDE;
        self.words[chunk / 64] & (1_u64 << (chunk % 64)) != 0
    }
}
impl Corridor {
    fn locate(&self, cell: CellCoord) -> Option<(usize, usize)> {
        let bounds = self.bounds?;
        bounds.index(cell)?;
        let x = (i64::from(cell.x) - i64::from(bounds.min().x)) as usize;
        let y = (i64::from(cell.y) - i64::from(bounds.min().y)) as usize;
        Some((
            (y / SIDE) * self.columns + x / SIDE,
            (y % SIDE) * SIDE + x % SIDE,
        ))
    }
    pub(crate) fn contains(&self, cell: CellCoord) -> bool {
        let Some((chunk, offset)) = self.locate(cell) else {
            return false;
        };
        if self.stamp[chunk] != self.generation {
            return false;
        }
        let label = self.labels[chunk][offset];
        label != 0 && self.visited[chunk] & (1_u64 << (label - 1)) != 0
    }
    pub(crate) fn chunk_corridor(&self) -> ChunkCorridor {
        let mut words = vec![0_u64; self.visited.len().div_ceil(64)];
        for (chunk, (&stamp, &visited)) in self.stamp.iter().zip(&self.visited).enumerate() {
            if stamp == self.generation && visited != 0 {
                words[chunk / 64] |= 1_u64 << (chunk % 64);
            }
        }
        ChunkCorridor {
            bounds: self.bounds.expect("queried component has bounds"),
            columns: self.columns,
            words,
        }
    }
    #[cfg(test)]
    pub(crate) fn target(
        &self,
        start: CellCoord,
        requested: CellCoord,
        occupied: impl Fn(CellCoord) -> bool,
        work: &mut ZoneWork,
    ) -> Result<CellCoord, SearchFailure> {
        self.target_with_policy(start, requested, occupied, work, false)
    }
    pub(crate) fn target_with_policy(
        &self,
        start: CellCoord,
        requested: CellCoord,
        occupied: impl Fn(CellCoord) -> bool,
        work: &mut ZoneWork,
        adjacent_only: bool,
    ) -> Result<CellCoord, SearchFailure> {
        if !self.contains(start) {
            return Err(SearchFailure::NoPath);
        }
        if !adjacent_only && self.contains(requested) {
            return Ok(requested);
        }
        work.rejected += 1;
        super::project(
            self.bounds.expect("queried component has bounds"),
            start,
            requested,
            |cell| self.contains(cell),
            occupied,
            work,
            adjacent_only,
        )
    }
}

#[derive(Default)]
pub(super) struct ChunkCache {
    entries: Vec<Entry>,
    next: usize,
    corridor: Corridor,
    queue: Vec<(usize, u8, usize)>,
    epoch: u64,
    active: Option<ActiveQuery>,
}

struct ActiveQuery {
    due: u64,
    owner: SlotHandle,
    last_frame: u64,
    epoch: u64,
    bounds: CellBounds,
    start: CellCoord,
    requested: CellCoord,
    surfaces: u8,
    mask: u16,
    corner_mode: engine_schema::CornerMode,
    head: usize,
    queue_hash: u64,
}

fn queue_hash(previous: u64, chunk: usize, label: u8, parent: usize) -> u64 {
    let parent = if parent == usize::MAX {
        u64::MAX
    } else {
        parent as u64
    };
    [chunk as u64, u64::from(label), parent]
        .into_iter()
        .fold(previous, |hash, value| {
            (hash ^ value).wrapping_mul(0x100000001b3)
        })
}

fn point(bounds: CellBounds, columns: usize, chunk: usize, offset: usize) -> CellCoord {
    let x = (chunk % columns) * SIDE + offset % SIDE;
    let y = (chunk / columns) * SIDE + offset / SIDE;
    CellCoord {
        x: (i64::from(bounds.min().x) + x as i64) as i32,
        y: (i64::from(bounds.min().y) + y as i64) as i32,
    }
}

fn clean_key(index: usize) -> u64 {
    let mut x = (index as u64).wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

fn build(map: &StaticMap, entry: &Entry, chunk: usize, blocked: u64) -> [u8; CELLS] {
    let mut labels = [0_u8; CELLS];
    let mut queue = [0_u8; CELLS];
    let mut next_label = 0_u8;
    for first in 0..CELLS {
        let cell = point(entry.bounds, entry.columns, chunk, first);
        if labels[first] != 0
            || blocked & (1_u64 << first) != 0
            || !super::available(map, cell, entry.surfaces, entry.mask)
        {
            continue;
        }
        next_label += 1;
        labels[first] = next_label;
        queue[0] = first as u8;
        let (mut head, mut end) = (0, 1);
        while head < end {
            let offset = queue[head] as usize;
            head += 1;
            let cell = point(entry.bounds, entry.columns, chunk, offset);
            let (x, y) = (offset % SIDE, offset / SIDE);
            let neighbors = if entry.corner_mode == engine_schema::CornerMode::Strict {
                &super::NEIGHBORS[..4]
            } else {
                &super::NEIGHBORS[..]
            };
            for &(dx, dy) in neighbors {
                let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                if !(0..SIDE as i32).contains(&nx) || !(0..SIDE as i32).contains(&ny) {
                    continue;
                }
                let to = ny as usize * SIDE + nx as usize;
                let target = point(entry.bounds, entry.columns, chunk, to);
                if labels[to] != 0
                    || blocked & (1_u64 << to) != 0
                    || !super::available(map, target, entry.surfaces, entry.mask)
                    || !super::can_cross_mask(
                        map,
                        cell,
                        target,
                        entry.surfaces,
                        entry.mask,
                        entry.corner_mode,
                    )
                {
                    continue;
                }
                labels[to] = next_label;
                queue[end] = to as u8;
                end += 1;
            }
        }
    }
    labels
}

impl ChunkCache {
    pub(super) fn expire(&mut self, frame: u64) {
        if self
            .active
            .as_ref()
            .is_some_and(|active| frame > active.last_frame.saturating_add(1))
        {
            self.active = None;
        }
    }

    fn route(&self, mut node: usize, bounds: CellBounds, columns: usize) -> ChunkCorridor {
        let count = self.corridor.visited.len();
        let rows = bounds.height().div_ceil(SIDE);
        let mut words = vec![0_u64; count.div_ceil(64)];
        while node != usize::MAX {
            let (chunk, _, parent) = self.queue[node];
            let x = chunk % columns;
            let y = chunk / columns;
            for yy in y.saturating_sub(1)..=(y + 1).min(rows - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(columns - 1) {
                    let index = yy * columns + xx;
                    words[index / 64] |= 1_u64 << (index % 64);
                }
            }
            node = parent;
        }
        ChunkCorridor {
            bounds,
            columns,
            words,
        }
    }

    pub(super) fn mark_dirty(&mut self, cell: CellCoord) {
        self.epoch = self.epoch.wrapping_add(1);
        self.active = None;
        for entry in &mut self.entries {
            if entry.bounds.index(cell).is_none() {
                continue;
            }
            let x = (i64::from(cell.x) - i64::from(entry.bounds.min().x)) as usize;
            let y = (i64::from(cell.y) - i64::from(entry.bounds.min().y)) as usize;
            let index = (y / SIDE) * entry.columns + x / SIDE;
            if !entry.chunks[index].dirty {
                entry.chunks[index].dirty = true;
                entry.clean_fingerprint ^= clean_key(index);
            }
        }
    }

    pub(super) fn hash(&self, h: &mut crate::hash::Fnv) {
        h.u64(self.entries.len() as u64);
        for entry in &self.entries {
            h.u8(entry.surfaces);
            h.u32(u32::from(entry.mask));
            h.u8(entry.corner_mode as u8);
            h.u64(entry.clean_fingerprint);
        }
        h.u64(self.next as u64);
        h.u64(self.epoch);
        if let Some(active) = &self.active {
            h.u8(1);
            h.u64(active.due);
            h.u32(active.owner.slot);
            h.u32(active.owner.generation);
            h.u64(active.last_frame);
            h.u64(active.epoch);
            h.u32(active.start.x as u32);
            h.u32(active.start.y as u32);
            h.u32(active.requested.x as u32);
            h.u32(active.requested.y as u32);
            h.u8(active.surfaces);
            h.u32(u32::from(active.mask));
            h.u8(active.corner_mode as u8);
            h.u64(active.head as u64);
            h.u64(active.queue_hash);
        } else {
            h.u8(0);
        }
    }

    fn ensure_entry(&mut self, bounds: CellBounds, profile: &SearchProfile<'_>) -> usize {
        let key = mask(profile);
        let surfaces = profile.surfaces & 3;
        if let Some(index) = self.entries.iter().position(|entry| {
            entry.bounds == bounds
                && entry.surfaces == surfaces
                && entry.mask == key
                && entry.corner_mode == profile.corner_mode
        }) {
            return index;
        }
        let columns = bounds.width().div_ceil(SIDE);
        let rows = bounds.height().div_ceil(SIDE);
        let entry = Entry {
            bounds,
            columns,
            surfaces,
            mask: key,
            corner_mode: profile.corner_mode,
            chunks: vec![Chunk::default(); columns * rows],
            clean_fingerprint: 0,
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

    fn prepare_chunk(
        &mut self,
        map: &StaticMap,
        entry_index: usize,
        chunk: usize,
        structural: &impl Fn(CellCoord) -> bool,
        blocked: &mut impl FnMut(CellCoord, &mut usize) -> Result<bool, SearchFailure>,
        budget: &mut usize,
    ) -> Result<(), SearchFailure> {
        if self.corridor.stamp[chunk] == self.corridor.generation {
            return Ok(());
        }
        let entry = &mut self.entries[entry_index];
        let build_work = if entry.corner_mode == engine_schema::CornerMode::Strict {
            BUILD_CARDINAL_WORK
        } else {
            BUILD_DIAGONAL_WORK
        };
        if entry.chunks[chunk].dirty {
            *budget = budget
                .checked_sub(build_work)
                .ok_or(SearchFailure::Budget)?;
            let mut bits = 0_u64;
            for offset in 0..CELLS {
                let cell = point(entry.bounds, entry.columns, chunk, offset);
                if entry.bounds.index(cell).is_some() && structural(cell) {
                    bits |= 1_u64 << offset;
                }
            }
            let labels = build(map, entry, chunk, bits);
            entry.chunks[chunk] = Chunk {
                labels,
                blocked: bits,
                dirty: false,
            };
            entry.clean_fingerprint ^= clean_key(chunk);
        }
        let base = &entry.chunks[chunk];
        let mut actual = base.blocked;
        let mut bits = base.blocked;
        while bits != 0 {
            *budget = budget.checked_sub(1).ok_or(SearchFailure::Budget)?;
            let offset = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            if !blocked(point(entry.bounds, entry.columns, chunk, offset), budget)? {
                actual &= !(1_u64 << offset);
            }
        }
        self.corridor.labels[chunk] = if actual == base.blocked {
            base.labels
        } else {
            *budget = budget
                .checked_sub(build_work)
                .ok_or(SearchFailure::Budget)?;
            build(map, entry, chunk, actual)
        };
        self.corridor.visited[chunk] = 0;
        self.corridor.stamp[chunk] = self.corridor.generation;
        Ok(())
    }

    /// Return a complete reachable set; insufficient work is not a wall.
    pub(super) fn component(
        &mut self,
        map: &StaticMap,
        request: ZoneRequest,
        profile: &SearchProfile<'_>,
        structural: impl Fn(CellCoord) -> bool,
        mut blocked: impl FnMut(CellCoord, &mut usize) -> Result<bool, SearchFailure>,
        budget: &mut usize,
    ) -> Result<ComponentResult<'_>, ZoneQueryError> {
        let ZoneRequest {
            start,
            requested,
            resume,
        } = request;
        let bounds = map.bounds().ok_or(SearchFailure::NoPath)?;
        let can_resume = self.active.as_ref().is_some_and(|active| {
            resume.is_some_and(|(due, owner, _)| due == active.due && owner == active.owner)
                && active.epoch == self.epoch
                && active.bounds == bounds
                && active.start == start
                && active.requested == requested
                && active.surfaces == profile.surfaces & 3
                && active.mask == mask(profile)
                && active.corner_mode == profile.corner_mode
        });
        if self.active.is_some() && !can_resume {
            if let Some((due, owner, frame)) = resume
                && self.active.as_ref().is_some_and(|active| {
                    (due == active.due && owner == active.owner)
                        || frame > active.last_frame.saturating_add(1)
                })
            {
                self.active = None;
            } else {
                return Err(ZoneQueryError::Busy);
            }
        }
        let entry_index = self.ensure_entry(bounds, profile);
        let entry = &self.entries[entry_index];
        let columns = entry.columns;
        let count = entry.chunks.len();
        let mut head;
        if can_resume {
            let active = self.active.as_mut().expect("checked active query");
            active.last_frame = resume.expect("resumed query has identity").2;
            head = active.head;
        } else {
            self.corridor.bounds = Some(bounds);
            self.corridor.columns = columns;
            self.corridor.labels.resize(count, [0; CELLS]);
            self.corridor.visited.resize(count, 0);
            self.corridor.stamp.resize(count, 0);
            if self.corridor.generation == u32::MAX {
                self.corridor.stamp.fill(0);
                self.corridor.generation = 0;
            }
            self.corridor.generation += 1;
            self.queue.clear();
            let (first_chunk, offset) = self.corridor.locate(start).ok_or(SearchFailure::NoPath)?;
            if let Err(error) = self.prepare_chunk(
                map,
                entry_index,
                first_chunk,
                &structural,
                &mut blocked,
                budget,
            ) {
                return Err(match error {
                    SearchFailure::Budget => ZoneQueryError::Busy,
                    SearchFailure::NoPath => ZoneQueryError::NoPath,
                });
            }
            let first = self.corridor.labels[first_chunk][offset];
            if first == 0 {
                return Err(ZoneQueryError::NoPath);
            }
            let Some(remaining) = budget.checked_sub(HALO_WORK) else {
                return Err(ZoneQueryError::Busy);
            };
            *budget = remaining;
            self.corridor.visited[first_chunk] |= 1_u64 << (first - 1);
            self.queue.push((first_chunk, first, usize::MAX));
            if self.corridor.contains(requested) {
                return Ok(ComponentResult::Connected(self.route(0, bounds, columns)));
            }
            if let Some((due, owner, frame)) = resume {
                self.active = Some(ActiveQuery {
                    due,
                    owner,
                    last_frame: frame,
                    epoch: self.epoch,
                    bounds,
                    start,
                    requested,
                    surfaces: profile.surfaces & 3,
                    mask: mask(profile),
                    corner_mode: profile.corner_mode,
                    head: 0,
                    queue_hash: queue_hash(0xcbf29ce484222325, first_chunk, first, usize::MAX),
                });
            }
            head = 0;
        }
        while head < self.queue.len() {
            let node = head;
            let (chunk, label, _) = self.queue[head];
            for offset in 0..CELLS {
                *budget = budget.checked_sub(1).ok_or(SearchFailure::Budget)?;
                if self.corridor.labels[chunk][offset] != label {
                    continue;
                }
                let cell = point(bounds, columns, chunk, offset);
                let neighbors = if profile.corner_mode == engine_schema::CornerMode::Strict {
                    &super::NEIGHBORS[..4]
                } else {
                    &super::NEIGHBORS[..]
                };
                for &(dx, dy) in neighbors {
                    *budget = budget.checked_sub(1).ok_or(SearchFailure::Budget)?;
                    let (Some(x), Some(y)) = (cell.x.checked_add(dx), cell.y.checked_add(dy))
                    else {
                        continue;
                    };
                    let target = CellCoord { x, y };
                    let Some((other, other_offset)) = self.corridor.locate(target) else {
                        continue;
                    };
                    if other == chunk
                        || !super::can_cross_mask(
                            map,
                            cell,
                            target,
                            profile.surfaces,
                            mask(profile),
                            profile.corner_mode,
                        )
                    {
                        continue;
                    }
                    self.prepare_chunk(map, entry_index, other, &structural, &mut blocked, budget)?;
                    let other_label = self.corridor.labels[other][other_offset];
                    if other_label == 0 {
                        continue;
                    }
                    let bit = 1_u64 << (other_label - 1);
                    if self.corridor.visited[other] & bit == 0 {
                        *budget = budget.checked_sub(HALO_WORK).ok_or(SearchFailure::Budget)?;
                        self.corridor.visited[other] |= bit;
                        self.queue.push((other, other_label, node));
                        if let Some(active) = &mut self.active {
                            active.queue_hash =
                                queue_hash(active.queue_hash, other, other_label, node);
                        }
                        if self.corridor.contains(requested) {
                            self.active = None;
                            return Ok(ComponentResult::Connected(self.route(
                                self.queue.len() - 1,
                                bounds,
                                columns,
                            )));
                        }
                    }
                }
            }
            head += 1;
            if let Some(active) = &mut self.active {
                active.head = head;
            }
        }
        self.active = None;
        Ok(ComponentResult::Disconnected(&self.corridor))
    }
}
