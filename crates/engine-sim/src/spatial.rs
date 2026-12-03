// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Map-bounded spatial queries over committed entity positions.

use super::{CellCoord, Layer, Position, SlotHandle, SpatialPose, StaticMap, storage::ScopedTags};
use engine_map::CellBounds;
use engine_schema::TagId;
use std::num::NonZeroU32;

pub(super) fn spend(budget: &mut usize) -> Result<(), ()> {
    *budget = budget.checked_sub(1).ok_or(())?;
    Ok(())
}

fn offsets(a: Position, b: Position) -> (i128, i128) {
    (
        i128::from(a.x.to_bits()) - i128::from(b.x.to_bits()),
        i128::from(a.y.to_bits()) - i128::from(b.y.to_bits()),
    )
}

/// Search origin and radius in Q32.32 map cells.
#[derive(Clone, Copy)]
pub(super) struct SearchArea {
    origin: Position,
    radius: i64,
    z: i64,
    shape: engine_schema::AreaShape,
}

impl SearchArea {
    pub(super) fn new(origin: Position, radius: i64) -> Result<Self, ()> {
        Self::world(
            SpatialPose {
                position: origin,
                z: super::SimFixed::from_bits(0),
                layer: Layer::Ground,
                surface_id: 0,
            },
            radius,
            engine_schema::AreaShape::Cylinder,
        )
    }

    pub(super) fn world(
        origin: SpatialPose,
        radius: i64,
        shape: engine_schema::AreaShape,
    ) -> Result<Self, ()> {
        (radius >= 0)
            .then_some(Self {
                origin: origin.position,
                radius,
                z: origin.z.to_bits(),
                shape,
            })
            .ok_or(())
    }

    pub(super) fn distance_squared(self, pose: SpatialPose) -> Option<i128> {
        let (dx, dy) = offsets(self.origin, pose.position);
        let mut squared = dx.checked_mul(dx)?.checked_add(dy.checked_mul(dy)?)?;
        if self.shape == engine_schema::AreaShape::Sphere {
            let dz = i128::from(self.z) - i128::from(pose.z.to_bits());
            squared = squared.checked_add(dz.checked_mul(dz)?)?;
        }
        (squared <= i128::from(self.radius).pow(2)).then_some(squared)
    }

    #[cfg(test)]
    fn circular_distance_squared(self, position: Position) -> Option<i128> {
        let (dx, dy) = offsets(self.origin, position);
        let squared = dx.checked_mul(dx)?.checked_add(dy.checked_mul(dy)?)?;
        (squared <= i128::from(self.radius).pow(2)).then_some(squared)
    }

    fn square_distance(self, position: Position) -> Option<i64> {
        let (dx, dy) = offsets(self.origin, position);
        let distance = dx.abs().max(dy.abs());
        (distance <= i128::from(self.radius)).then_some(distance as i64)
    }

    pub(super) fn splash_distance(
        self,
        position: Position,
        shape: engine_schema::SplashShape,
    ) -> Option<i64> {
        match shape {
            engine_schema::SplashShape::Square => self.square_distance(position),
            engine_schema::SplashShape::Circle => {
                let (dx, dy) = offsets(self.origin, position);
                let squared = dx.checked_mul(dx)?.checked_add(dy.checked_mul(dy)?)?;
                (squared <= i128::from(self.radius).pow(2))
                    .then(|| (squared as u128).isqrt() as i64)
            }
        }
    }

    pub(super) fn clipped_cells(self, bounds: CellBounds) -> Option<(CellCoord, CellCoord)> {
        let radius = i128::from(self.radius);
        let clip_axis = |origin: i64, first: i32, length: usize| {
            let origin = i128::from(origin);
            let first = i128::from(first);
            let lower = ((origin - radius) >> 32).max(first);
            let upper = ((origin + radius) >> 32).min(first + length as i128 - 1);
            (lower <= upper).then_some((lower as i32, upper as i32))
        };
        let (left, right) = clip_axis(self.origin.x.to_bits(), bounds.min().x, bounds.width())?;
        let (top, bottom) = clip_axis(self.origin.y.to_bits(), bounds.min().y, bounds.height())?;
        Some((
            CellCoord { x: left, y: top },
            CellCoord {
                x: right,
                y: bottom,
            },
        ))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Membership {
    Ground,
    GroundWithVitality,
    Vitality,
    Other,
}

impl Membership {
    pub(super) fn for_pose(pose: SpatialPose, vitality: bool) -> Self {
        if is_base_ground(pose) {
            Self::ground(vitality)
        } else if vitality {
            Self::Vitality
        } else {
            Self::Other
        }
    }
    pub(super) fn ground(has_vitality: bool) -> Self {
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

pub(super) fn is_base_ground(pose: SpatialPose) -> bool {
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
pub(super) struct SpatialIndex {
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
    pub(super) fn new(map: Option<&StaticMap>) -> Self {
        let bounds = map.and_then(StaticMap::bounds);
        let chunk_width = bounds.map_or(0, |b| b.width().div_ceil(8));
        let chunk_height = bounds.map_or(0, |b| b.height().div_ceil(8));
        Self {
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

    pub(super) fn insert(&mut self, entity: SlotHandle, pos: Position, membership: Membership) {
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

    pub(super) fn remove(&mut self, entity: SlotHandle, pos: Position, membership: Membership) {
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

    pub(super) fn configure_tags(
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
    pub(super) fn update_tag(
        &mut self,
        entity: SlotHandle,
        pos: Position,
        tag: engine_schema::TagId,
        old: bool,
        present: bool,
    ) {
        self.update_tag_indexed(entity, pos, tag, old, present, true);
    }

    pub(super) fn update_tag_indexed(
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

    pub(super) fn clear_tags(&mut self, entity: SlotHandle) {
        if let Some(tags) = self.entity_tags.get_mut(entity.slot as usize) {
            tags.clear();
        }
    }

    pub(super) fn moved(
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

    /// Visit exact circular matches. The consumer commits only on success.
    #[cfg(test)]
    pub(super) fn visit_vitality(
        &self,
        area: SearchArea,
        resolve_pose: impl Fn(u32) -> Option<(SlotHandle, SpatialPose)>,
        budget: &mut usize,
        visit: impl FnMut(SlotHandle, SpatialPose, i128, &mut usize) -> Result<(), ()>,
    ) -> Result<(), ()> {
        self.visit_area(area, None, resolve_pose, budget, visit)
    }

    pub(super) fn visit_area(
        &self,
        area: SearchArea,
        index_tag: Option<TagId>,
        resolve_pose: impl Fn(u32) -> Option<(SlotHandle, SpatialPose)>,
        budget: &mut usize,
        mut visit: impl FnMut(SlotHandle, SpatialPose, i128, &mut usize) -> Result<(), ()>,
    ) -> Result<(), ()> {
        let Some(bounds) = self.bounds else {
            return Ok(());
        };
        let Some((first, last)) = area.clipped_cells(bounds) else {
            return Ok(());
        };
        let (left, top) = Self::chunk_coordinates(bounds, first);
        let (right, bottom) = Self::chunk_coordinates(bounds, last);
        for y in top..=bottom {
            for x in left..=right {
                spend(budget)?;
                let chunk = y * self.chunk_width + x;
                if let Some(tag) = index_tag {
                    let tags = &self.tagged[chunk];
                    if let Ok(index) = tags.binary_search_by_key(&tag, |entry| entry.0) {
                        for slot in tags[index].1.iter() {
                            spend(budget)?;
                            if let Some((entity, pose)) = resolve_pose(slot as u32)
                                && let Some(distance) = area.distance_squared(pose)
                            {
                                visit(entity, pose, distance, budget)?;
                            }
                        }
                    }
                } else {
                    for lane in 0..2 {
                        let mut key = self.vitality.heads[chunk * 2 + lane];
                        while let Some(slot) = key {
                            spend(budget)?;
                            let link = self.vitality.links[slot_index(slot)].unwrap();
                            if let Some((entity, pose)) = resolve_pose(link.entity.slot)
                                && entity == link.entity
                                && let Some(distance) = area.distance_squared(pose)
                            {
                                visit(entity, pose, distance, budget)?;
                            }
                            key = link.next;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn visit_ground_cell(
        &self,
        cell: CellCoord,
        budget: &mut usize,
        mut visit: impl FnMut(SlotHandle),
    ) -> Result<(), ()> {
        let Some((chunk, offset)) = self.cell_index(cell) else {
            return Ok(());
        };
        spend(budget)?;
        let mut key = self.ground_heads[chunk]
            .as_ref()
            .and_then(|page| page.heads[offset]);
        while let Some(slot) = key {
            spend(budget)?;
            let link = self.ground_links[slot_index(slot)].unwrap();
            visit(link.entity);
            key = link.next;
        }
        Ok(())
    }

    pub(super) fn in_splash(
        &self,
        area: SearchArea,
        shape: engine_schema::SplashShape,
        resolve_pose: impl Fn(u32) -> Option<(SlotHandle, SpatialPose)>,
        layer: Layer,
        surface_id: u16,
        budget: &mut usize,
    ) -> Result<Vec<(SlotHandle, i64)>, ()> {
        let mut matches = Vec::new();
        let Some(bounds) = self.bounds else {
            return Ok(matches);
        };
        let Some((first, last)) = area.clipped_cells(bounds) else {
            return Ok(matches);
        };
        let (left, top) = Self::chunk_coordinates(bounds, first);
        let (right, bottom) = Self::chunk_coordinates(bounds, last);
        for y in top..=bottom {
            for x in left..=right {
                spend(budget)?;
                if layer == Layer::Ground && surface_id == 0 {
                    if let Some(page) = &self.ground_heads[y * self.chunk_width + x] {
                        let base_x = i64::from(bounds.min().x) + (x as i64) * 8;
                        let base_y = i64::from(bounds.min().y) + (y as i64) * 8;
                        let start_x = (i64::from(first.x) - base_x).max(0) as usize;
                        let end_x = (i64::from(last.x) - base_x).min(7) as usize;
                        let start_y = (i64::from(first.y) - base_y).max(0) as usize;
                        let end_y = (i64::from(last.y) - base_y).min(7) as usize;
                        let row_mask = ((1_u64 << (end_x - start_x + 1)) - 1) << start_x;
                        let mut clipped = 0_u64;
                        for row in start_y..=end_y {
                            clipped |= row_mask << (row * 8);
                        }
                        let mut occupied = page.occupied & clipped;
                        while occupied != 0 {
                            let offset = occupied.trailing_zeros() as usize;
                            occupied &= occupied - 1;
                            let mut key = page.heads[offset];
                            while let Some(slot) = key {
                                spend(budget)?;
                                let link = self.ground_links[slot_index(slot)].unwrap();
                                if let Some((entity, pose)) = resolve_pose(link.entity.slot)
                                    && entity == link.entity
                                    && is_base_ground(pose)
                                    && let Some(distance) =
                                        area.splash_distance(pose.position, shape)
                                {
                                    matches.push((entity, distance));
                                }
                                key = link.next;
                            }
                        }
                    }
                    continue;
                }
                let mut key = self.vitality.heads[(y * self.chunk_width + x) * 2 + 1];
                while let Some(slot) = key {
                    spend(budget)?;
                    let link = self.vitality.links[slot_index(slot)].unwrap();
                    if let Some((entity, pose)) = resolve_pose(link.entity.slot)
                        && entity == link.entity
                        && pose.layer == layer
                        && pose.surface_id == surface_id
                        && let Some(distance) = area.splash_distance(pose.position, shape)
                    {
                        matches.push((entity, distance));
                    }
                    key = link.next;
                }
            }
        }
        matches.sort_unstable_by_key(|&(entity, _)| entity);
        Ok(matches)
    }

    #[cfg(test)]
    fn ground_in_square(
        &self,
        area: SearchArea,
        resolve_pose: impl Fn(SlotHandle) -> Option<SpatialPose>,
        budget: &mut usize,
    ) -> Result<Vec<(SlotHandle, i64)>, ()> {
        self.in_splash(
            area,
            engine_schema::SplashShape::Square,
            |slot| {
                let entity = self.ground_links.get(slot as usize)?.as_ref()?.entity;
                Some((entity, resolve_pose(entity)?))
            },
            Layer::Ground,
            0,
            budget,
        )
    }

    pub(super) fn ground_in_cell(
        &self,
        cell: CellCoord,
        budget: &mut usize,
        matches: &mut Vec<SlotHandle>,
    ) -> Result<(), ()> {
        matches.clear();
        if self
            .visit_ground_cell(cell, budget, |entity| matches.push(entity))
            .is_err()
        {
            matches.clear();
            return Err(());
        }
        matches.sort_unstable();
        Ok(())
    }
}

#[cfg(test)]
mod tests;
