// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Map-bounded spatial queries over committed entity positions.

mod queries;

use super::{CellCoord, Layer, Position, SlotHandle, SpatialPose, StaticMap, storage::ScopedTags};
use engine_map::CellBounds;
use engine_schema::TagId;
use std::num::NonZeroU32;

pub(crate) fn spend(budget: &mut usize) -> Result<(), ()> {
    *budget = budget.checked_sub(1).ok_or(())?;
    Ok(())
}

mod geometry;
mod surface_domain;
pub(crate) use geometry::{Direction, SearchArea};
pub(crate) use surface_domain::local_domain;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Membership {
    Ground,
    GroundWithVitality,
    Vitality,
    Other,
}

impl Membership {
    pub(crate) fn for_pose(pose: SpatialPose, vitality: bool) -> Self {
        if is_base_ground(pose) {
            Self::ground(vitality)
        } else if vitality {
            Self::Vitality
        } else {
            Self::Other
        }
    }
    pub(crate) fn ground(has_vitality: bool) -> Self {
        if has_vitality {
            Self::GroundWithVitality
        } else {
            Self::Ground
        }
    }

    fn has_ground(self) -> bool {
        matches!(self, Self::Ground | Self::GroundWithVitality)
    }

    fn has_vitality(self) -> bool {
        matches!(self, Self::Vitality | Self::GroundWithVitality)
    }
}

pub(crate) fn is_base_ground(pose: SpatialPose) -> bool {
    pose.layer == Layer::Ground && pose.surface_id == 0
}

fn slot_key(slot: u32) -> NonZeroU32 {
    NonZeroU32::new(slot + 1).expect("bounded entity slot")
}

fn slot_index(key: NonZeroU32) -> usize {
    (key.get() - 1) as usize
}

#[derive(Clone, Copy)]
struct GroundLink {
    entity: SlotHandle,
    previous: Option<NonZeroU32>,
    next: Option<NonZeroU32>,
}

struct GroundPage {
    heads: [Option<NonZeroU32>; 64],
    occupied: u64,
}

struct ChunkList {
    heads: Vec<Option<NonZeroU32>>,
    links: Vec<Option<GroundLink>>,
}

impl ChunkList {
    fn new(count: usize) -> Self {
        Self {
            heads: vec![None; count],
            links: Vec::new(),
        }
    }

    fn insert(&mut self, chunk: usize, entity: SlotHandle) {
        let slot = entity.slot as usize;
        if self.links.len() <= slot {
            self.links.resize(slot + 1, None);
        }
        assert!(self.links[slot].is_none(), "duplicate chunk membership");
        let key = slot_key(entity.slot);
        let next = self.heads[chunk].replace(key);
        if let Some(next) = next {
            self.links[slot_index(next)].as_mut().unwrap().previous = Some(key);
        }
        self.links[slot] = Some(GroundLink {
            entity,
            previous: None,
            next,
        });
    }

    fn remove(&mut self, chunk: usize, entity: SlotHandle) {
        let link = self.links[entity.slot as usize]
            .take()
            .expect("live chunk membership");
        assert_eq!(link.entity, entity, "chunk generation mismatch");
        if let Some(previous) = link.previous {
            self.links[slot_index(previous)].as_mut().unwrap().next = link.next;
        } else {
            self.heads[chunk] = link.next;
        }
        if let Some(next) = link.next {
            self.links[slot_index(next)].as_mut().unwrap().previous = link.previous;
        }
    }
}

/// Chunk memberships derive from committed poses, vitality and interaction
/// tags. Ground cells are indexed only inside chunks used by ground entities.
pub(crate) struct SpatialIndex {
    // Derived from immutable rules. No per-entity cache or second spatial index.
    centers: Vec<(i64, i64)>,
    pub(crate) center_margin: i64,
    bounds: Option<CellBounds>,
    chunk_width: usize,
    vitality: ChunkList,
    tagged: Vec<Vec<(TagId, ScopedTags)>>,
    tracked_tags: Vec<bool>,
    entity_tags: Vec<Vec<TagId>>,
    ground_heads: Vec<Option<Box<GroundPage>>>,
    #[cfg(test)]
    ground_page_allocations: usize,
    ground_links: Vec<Option<GroundLink>>,
}

impl SpatialIndex {
    pub(crate) fn configure_centers(&mut self, templates: &[engine_schema::EntityDef]) {
        self.centers = templates
            .iter()
            .map(|template| {
                let axis = |project: fn(&(i32, i32)) -> i32| {
                    let mut values = template.footprint.iter().map(project);
                    let Some(first) = values.next() else { return 0 };
                    let (min, max) =
                        values.fold((first, first), |(lo, hi), v| (lo.min(v), hi.max(v)));
                    (i64::from(min) + i64::from(max)) << 31
                };
                (axis(|v| v.0), axis(|v| v.1))
            })
            .collect();
        self.center_margin = self
            .centers
            .iter()
            .map(|&(x, y)| x.saturating_abs().max(y.saturating_abs()))
            .max()
            .unwrap_or(0);
    }

    /// Locator keys store anchors. A cell-radius lookup uses center cells
    /// and floors both positions. Bound the extra distance independently for
    /// each indexed template, not by the largest unrelated footprint.
    pub(crate) fn cell_lookup_radius(&self, id: usize, radius: u16) -> i64 {
        let (dx, dy) = self.centers[id];
        let slack = dx.saturating_abs().saturating_add(dy.saturating_abs());
        ((i64::from(radius) + 2) << 32).saturating_add(slack)
    }
    pub(crate) fn center(&self, id: usize, mut pose: SpatialPose) -> Option<SpatialPose> {
        let &(dx, dy) = self.centers.get(id)?;
        let position = &mut pose.position;
        position.x = super::SimFixed::from_bits(position.x.to_bits().checked_add(dx)?);
        position.y = super::SimFixed::from_bits(position.y.to_bits().checked_add(dy)?);
        Some(pose)
    }

    pub(crate) fn new(map: Option<&StaticMap>) -> Self {
        let bounds = map.and_then(StaticMap::bounds);
        let chunk_width = bounds.map_or(0, |b| b.width().div_ceil(8));
        let chunk_height = bounds.map_or(0, |b| b.height().div_ceil(8));
        Self {
            centers: Vec::new(),
            center_margin: 0,
            bounds,
            chunk_width,
            vitality: ChunkList::new(chunk_width * chunk_height * 2),
            tagged: vec![Vec::new(); chunk_width * chunk_height],
            tracked_tags: Vec::new(),
            entity_tags: Vec::new(),
            ground_heads: (0..chunk_width * chunk_height).map(|_| None).collect(),
            #[cfg(test)]
            ground_page_allocations: 0,
            ground_links: Vec::new(),
        }
    }

    fn chunk_coordinates(bounds: CellBounds, cell: CellCoord) -> (usize, usize) {
        (
            ((i64::from(cell.x) - i64::from(bounds.min().x)) as usize) / 8,
            ((i64::from(cell.y) - i64::from(bounds.min().y)) as usize) / 8,
        )
    }

    fn chunk(&self, cell: CellCoord) -> Option<usize> {
        let bounds = self.bounds?;
        bounds.index(cell)?;
        let (x, y) = Self::chunk_coordinates(bounds, cell);
        Some(y * self.chunk_width + x)
    }

    fn cell_index(&self, cell: CellCoord) -> Option<(usize, usize)> {
        let bounds = self.bounds?;
        bounds.index(cell)?;
        let dx = (i64::from(cell.x) - i64::from(bounds.min().x)) as usize;
        let dy = (i64::from(cell.y) - i64::from(bounds.min().y)) as usize;
        Some(((dy / 8) * self.chunk_width + dx / 8, (dy % 8) * 8 + dx % 8))
    }

    pub(crate) fn insert(&mut self, entity: SlotHandle, pos: Position, membership: Membership) {
        let cell = pos.cell_floor();
        if membership.has_ground() {
            self.insert_ground(entity, cell);
        }
        if let Some(index) = self.chunk(cell) {
            if membership.has_vitality() {
                self.vitality
                    .insert(index * 2 + usize::from(!membership.has_ground()), entity);
            }
            if let Some(tags) = self.entity_tags.get(entity.slot as usize) {
                for &tag in tags {
                    Self::set_chunk_tag(&mut self.tagged[index], tag, entity.slot, true);
                }
            }
        }
    }

    pub(crate) fn remove(&mut self, entity: SlotHandle, pos: Position, membership: Membership) {
        let cell = pos.cell_floor();
        if membership.has_ground()
            && let Some(empty) = self.remove_ground(entity, cell)
        {
            self.ground_heads[empty] = None;
        }
        if let Some(index) = self.chunk(cell) {
            if membership.has_vitality() {
                self.vitality
                    .remove(index * 2 + usize::from(!membership.has_ground()), entity);
            }
            if let Some(tags) = self.entity_tags.get(entity.slot as usize) {
                for &tag in tags {
                    Self::set_chunk_tag(&mut self.tagged[index], tag, entity.slot, false);
                }
            }
        }
    }

    fn set_chunk_tag(chunk: &mut Vec<(TagId, ScopedTags)>, tag: TagId, slot: u32, present: bool) {
        match chunk.binary_search_by_key(&tag, |entry| entry.0) {
            Ok(index) => {
                chunk[index].1.set(slot as usize, present);
                if chunk[index].1.is_empty() {
                    chunk.remove(index);
                }
            }
            Err(index) if present => {
                let mut slots = ScopedTags::default();
                slots.set(slot as usize, true);
                chunk.insert(index, (tag, slots));
            }
            Err(_) => {}
        }
    }

    pub(crate) fn configure_tags(
        &mut self,
        count: usize,
        tags: impl Iterator<Item = engine_schema::TagId>,
    ) {
        self.tracked_tags = vec![false; count];
        for tag in tags {
            if let Some(tracked) = self.tracked_tags.get_mut(tag.0 as usize) {
                *tracked = true;
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn update_tag(
        &mut self,
        entity: SlotHandle,
        pos: Position,
        tag: engine_schema::TagId,
        old: bool,
        present: bool,
    ) {
        self.update_tag_indexed(entity, pos, tag, old, present, true);
    }

    pub(crate) fn update_tag_indexed(
        &mut self,
        entity: SlotHandle,
        pos: Position,
        tag: engine_schema::TagId,
        old: bool,
        present: bool,
        indexed: bool,
    ) {
        if old == present
            || !self
                .tracked_tags
                .get(tag.0 as usize)
                .copied()
                .unwrap_or(false)
        {
            return;
        }
        let slot = entity.slot as usize;
        if self.entity_tags.len() <= slot {
            self.entity_tags.resize_with(slot + 1, Vec::new);
        }
        let tags = &mut self.entity_tags[slot];
        match tags.binary_search(&tag) {
            Err(index) if present => tags.insert(index, tag),
            Ok(index) if !present => {
                tags.remove(index);
            }
            _ => return,
        }
        if indexed && let Some(index) = self.chunk(pos.cell_floor()) {
            Self::set_chunk_tag(&mut self.tagged[index], tag, entity.slot, present);
        }
    }

    pub(crate) fn clear_tags(&mut self, entity: SlotHandle) {
        if let Some(tags) = self.entity_tags.get_mut(entity.slot as usize) {
            tags.clear();
        }
    }

    pub(crate) fn moved(
        &mut self,
        entity: SlotHandle,
        old: Position,
        new: Position,
        membership: Membership,
    ) {
        let old = old.cell_floor();
        let new = new.cell_floor();
        if old == new {
            return;
        }
        if membership.has_ground() {
            let empty = self.remove_ground(entity, old);
            self.insert_ground(entity, new);
            if let Some(empty) = empty
                && self.ground_heads[empty]
                    .as_ref()
                    .is_some_and(|page| page.occupied == 0)
            {
                self.ground_heads[empty] = None;
            }
        }
        let old = self.chunk(old);
        let new = self.chunk(new);
        if old != new {
            let tags = self
                .entity_tags
                .get(entity.slot as usize)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            if let Some(index) = old {
                if membership.has_vitality() {
                    self.vitality
                        .remove(index * 2 + usize::from(!membership.has_ground()), entity);
                }
                for &tag in tags {
                    Self::set_chunk_tag(&mut self.tagged[index], tag, entity.slot, false);
                }
            }
            if let Some(index) = new {
                if membership.has_vitality() {
                    self.vitality
                        .insert(index * 2 + usize::from(!membership.has_ground()), entity);
                }
                for &tag in tags {
                    Self::set_chunk_tag(&mut self.tagged[index], tag, entity.slot, true);
                }
            }
        }
    }

    fn insert_ground(&mut self, entity: SlotHandle, cell: CellCoord) {
        let Some((chunk, offset)) = self.cell_index(cell) else {
            return;
        };
        let slot = entity.slot as usize;
        if self.ground_links.len() <= slot {
            self.ground_links.resize(slot + 1, None);
        }
        assert!(
            self.ground_links[slot].is_none(),
            "duplicate ground membership"
        );
        let key = slot_key(entity.slot);
        #[cfg(test)]
        if self.ground_heads[chunk].is_none() {
            self.ground_page_allocations += 1;
        }
        let page = self.ground_heads[chunk].get_or_insert_with(|| {
            Box::new(GroundPage {
                heads: [None; 64],
                occupied: 0,
            })
        });
        let next = page.heads[offset].replace(key);
        page.occupied |= 1_u64 << offset;
        if let Some(next) = next {
            self.ground_links[slot_index(next)]
                .as_mut()
                .unwrap()
                .previous = Some(key);
        }
        self.ground_links[slot] = Some(GroundLink {
            entity,
            previous: None,
            next,
        });
    }

    fn remove_ground(&mut self, entity: SlotHandle, cell: CellCoord) -> Option<usize> {
        let (chunk, offset) = self.cell_index(cell)?;
        let link = self.ground_links[entity.slot as usize]
            .take()
            .expect("live ground membership");
        assert_eq!(link.entity, entity, "ground generation mismatch");
        let emptied = if let Some(previous) = link.previous {
            self.ground_links[slot_index(previous)]
                .as_mut()
                .unwrap()
                .next = link.next;
            false
        } else {
            let page = self.ground_heads[chunk].as_mut().unwrap();
            page.heads[offset] = link.next;
            if link.next.is_none() {
                page.occupied &= !(1_u64 << offset);
            }
            page.occupied == 0
        };
        if let Some(next) = link.next {
            self.ground_links[slot_index(next)]
                .as_mut()
                .unwrap()
                .previous = link.previous;
        }
        emptied.then_some(chunk)
    }
}

#[cfg(test)]
mod tests;
