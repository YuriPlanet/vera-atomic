// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Map-bounded spatial queries over committed entity positions.

use super::{CellCoord, Layer, Position, SlotHandle, SpatialPose, StaticMap, storage::ScopedTags};
use engine_map::CellBounds;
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
}

impl SearchArea {
    pub(super) fn new(origin: Position, radius: i64) -> Result<Self, ()> {
        (radius >= 0).then_some(Self { origin, radius }).ok_or(())
    }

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

    fn clipped_cells(self, bounds: CellBounds) -> Option<(CellCoord, CellCoord)> {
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
}

impl Membership {
    pub(super) fn for_pose(pose: SpatialPose, vitality: bool) -> Option<Self> {
        if is_base_ground(pose) {
            Some(Self::ground(vitality))
        } else if vitality {
            Some(Self::Vitality)
        } else {
            None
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

/// The world owns positions and entity lifetimes. These two memberships are
/// derived from that same state and contain no movement reservations.
pub(super) struct SpatialIndex {
    bounds: Option<CellBounds>,
    chunk_width: usize,
    vitality_chunks: Vec<ScopedTags>,
    ground_heads: Vec<Option<NonZeroU32>>,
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
            vitality_chunks: vec![ScopedTags::default(); chunk_width * chunk_height],
            ground_heads: vec![None; bounds.map_or(0, CellBounds::len)],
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

    fn cell_index(&self, cell: CellCoord) -> Option<usize> {
        Some(self.bounds?.index(cell)?.as_usize())
    }

    pub(super) fn insert(&mut self, entity: SlotHandle, pos: Position, membership: Membership) {
        let cell = pos.cell_floor();
        if membership.has_ground() {
            self.insert_ground(entity, cell);
        }
        if membership.has_vitality()
            && let Some(index) = self.chunk(cell)
        {
            self.vitality_chunks[index].set(entity.slot as usize, true);
        }
    }

    pub(super) fn remove(&mut self, entity: SlotHandle, pos: Position, membership: Membership) {
        let cell = pos.cell_floor();
        if membership.has_ground() {
            self.remove_ground(entity, cell);
        }
        if membership.has_vitality()
            && let Some(index) = self.chunk(cell)
        {
            self.vitality_chunks[index].set(entity.slot as usize, false);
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
            self.remove_ground(entity, old);
            self.insert_ground(entity, new);
        }
        if membership.has_vitality() {
            let old = self.chunk(old);
            let new = self.chunk(new);
            if old != new {
                if let Some(index) = old {
                    self.vitality_chunks[index].set(entity.slot as usize, false);
                }
                if let Some(index) = new {
                    self.vitality_chunks[index].set(entity.slot as usize, true);
                }
            }
        }
    }

    fn insert_ground(&mut self, entity: SlotHandle, cell: CellCoord) {
        let Some(cell) = self.cell_index(cell) else {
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
        let next = self.ground_heads[cell].replace(key);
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

    fn remove_ground(&mut self, entity: SlotHandle, cell: CellCoord) {
        let Some(cell) = self.cell_index(cell) else {
            return;
        };
        let link = self.ground_links[entity.slot as usize]
            .take()
            .expect("live ground membership");
        assert_eq!(link.entity, entity, "ground generation mismatch");
        if let Some(previous) = link.previous {
            self.ground_links[slot_index(previous)]
                .as_mut()
                .unwrap()
                .next = link.next;
        } else {
            self.ground_heads[cell] = link.next;
        }
        if let Some(next) = link.next {
            self.ground_links[slot_index(next)]
                .as_mut()
                .unwrap()
                .previous = link.previous;
        }
    }

    /// Visit exact circular matches. The consumer commits only on success.
    pub(super) fn visit_vitality(
        &self,
        area: SearchArea,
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
                for slot in self.vitality_chunks[y * self.chunk_width + x].iter() {
                    spend(budget)?;
                    if let Some((entity, pose)) = resolve_pose(slot as u32)
                        && let Some(distance) = area.circular_distance_squared(pose.position)
                    {
                        visit(entity, pose, distance, budget)?;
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
        let Some(cell) = self.cell_index(cell) else {
            return Ok(());
        };
        spend(budget)?;
        let mut key = self.ground_heads[cell];
        while let Some(slot) = key {
            spend(budget)?;
            let link = self.ground_links[slot_index(slot)].unwrap();
            visit(link.entity);
            key = link.next;
        }
        Ok(())
    }

    pub(super) fn ground_in_square(
        &self,
        area: SearchArea,
        resolve_pose: impl Fn(SlotHandle) -> Option<SpatialPose>,
        budget: &mut usize,
    ) -> Result<Vec<(SlotHandle, i64)>, ()> {
        let mut matches = Vec::new();
        let Some((first, last)) = self.bounds.and_then(|bounds| area.clipped_cells(bounds)) else {
            return Ok(matches);
        };
        for y in first.y..=last.y {
            for x in first.x..=last.x {
                self.visit_ground_cell(CellCoord { x, y }, budget, |entity| {
                    if let Some(pose) = resolve_pose(entity).filter(|&pose| is_base_ground(pose))
                        && let Some(distance) = area.square_distance(pose.position)
                    {
                        matches.push((entity, distance));
                    }
                })?;
            }
        }
        matches.sort_unstable_by_key(|&(entity, _)| entity);
        Ok(matches)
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
