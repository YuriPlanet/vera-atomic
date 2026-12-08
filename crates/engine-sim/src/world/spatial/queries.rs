// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl SpatialIndex {
    #[cfg(test)]
    pub(super) fn ground_in_square(
        &self,
        area: SearchArea,
        resolve_pose: impl Fn(SlotHandle) -> Option<SpatialPose>,
        budget: &mut usize,
    ) -> Result<Vec<(SlotHandle, i64)>, ()> {
        let mut matches = Vec::new();
        self.visit_area_in_lane(
            area.square(),
            None,
            Some(0),
            |slot| {
                let entity = self.ground_links.get(slot as usize)?.as_ref()?.entity;
                Some((entity, resolve_pose(entity)?))
            },
            budget,
            |entity, _, distance, _| {
                matches.push((entity, (distance as u128).isqrt() as i64));
                Ok(())
            },
        )?;
        matches.sort_unstable_by_key(|entry| entry.0);
        Ok(matches)
    }
    /// Visit exact circular matches. The consumer commits only on success.
    #[cfg(test)]
    pub(crate) fn visit_vitality(
        &self,
        area: SearchArea,
        resolve_pose: impl Fn(u32) -> Option<(SlotHandle, SpatialPose)>,
        budget: &mut usize,
        visit: impl FnMut(SlotHandle, SpatialPose, i128, &mut usize) -> Result<(), ()>,
    ) -> Result<(), ()> {
        self.visit_area(area, None, resolve_pose, budget, visit)
    }

    pub(crate) fn visit_area(
        &self,
        area: SearchArea,
        index_tag: Option<TagId>,
        resolve_pose: impl Fn(u32) -> Option<(SlotHandle, SpatialPose)>,
        budget: &mut usize,
        visit: impl FnMut(SlotHandle, SpatialPose, i128, &mut usize) -> Result<(), ()>,
    ) -> Result<(), ()> {
        self.visit_area_in_lane(area, index_tag, None, resolve_pose, budget, visit)
    }

    pub(crate) fn visit_area_in_lane(
        &self,
        area: SearchArea,
        index_tag: Option<TagId>,
        requested_lane: Option<usize>,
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
                } else if requested_lane == Some(0) {
                    // Base-ground pages give exact cell clipping without scanning
                    // unrelated vitality entries in the same spatial chunk.
                    let Some(page) = &self.ground_heads[chunk] else {
                        continue;
                    };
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
                            if self
                                .vitality
                                .links
                                .get(link.entity.slot as usize)
                                .and_then(|value| *value)
                                .is_some_and(|value| value.entity == link.entity)
                                && let Some((entity, pose)) = resolve_pose(link.entity.slot)
                                && entity == link.entity
                                && is_base_ground(pose)
                                && let Some(distance) = area.distance_squared(pose)
                            {
                                visit(entity, pose, distance, budget)?;
                            }
                            key = link.next;
                        }
                    }
                } else {
                    for lane in 0..2 {
                        if requested_lane.is_some_and(|wanted| wanted != lane) {
                            continue;
                        }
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

    pub(super) fn visit_ground_cell(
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

    pub(crate) fn ground_in_cell(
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
