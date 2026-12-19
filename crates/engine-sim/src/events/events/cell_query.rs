// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic, bounded queries over map cells using the current event snapshot.

use super::*;
use engine_schema::{
    CellBlockFilter, CellOccupancyFilter, CellPlacementOrder, CellQueryDef, CellQueryShape,
    CellResourceFilter, CellSelector,
};

fn spend(remaining: &mut usize) -> Result<(), ()> {
    *remaining = remaining.checked_sub(1).ok_or(())?;
    Ok(())
}

impl Sim {
    pub(super) fn footprint_center(&self, event: Event) -> Option<SpatialPose> {
        let entity = event.entity()?;
        let mut pose = self.spatial_pose_slot(entity)?;
        let footprint = &self.rules.templates()[self.template_slot(entity)?.0 as usize].footprint;
        let mut x = (i32::MAX, i32::MIN);
        let mut y = x;
        for &(dx, dy) in footprint {
            x = (x.0.min(dx), x.1.max(dx));
            y = (y.0.min(dy), y.1.max(dy));
        }
        if !footprint.is_empty() {
            let offset = |v: SimFixed, (a, b): (i32, i32)| {
                v.to_bits()
                    .checked_add((i64::from(a) + i64::from(b)).checked_mul(1 << 31)?)
                    .map(SimFixed::from_bits)
            };
            pose.position.x = offset(pose.position.x, x)?;
            pose.position.y = offset(pose.position.y, y)?;
        }
        Some(pose)
    }
    pub(super) fn resolve_cell_selector(
        &self,
        event: Event,
        selector: CellSelector,
        bound_target: Option<SlotHandle>,
    ) -> Option<CellCoord> {
        match selector {
            CellSelector::TargetCell => event.target_cell,
            CellSelector::Actor(ActorSelector::FootprintCenter) => {
                Some(self.footprint_center(event)?.position.cell_floor())
            }
            CellSelector::Actor(actor) => {
                let target = if actor == ActorSelector::Target {
                    bound_target.map(SlotTarget::Entity)
                } else {
                    None
                }
                .or_else(|| self.actor_target(event, actor))?;
                let SlotTarget::Entity(entity) = target else {
                    return None;
                };
                self.position_slot(entity).map(Position::cell_floor)
            }
        }
    }

    /// Reuse the transform preflight for every candidate. A query grants no
    /// lease, so arrival still has to pass the ordinary placement transaction.
    fn resource_site(
        &self,
        center: CellCoord,
        event: Event,
        query: CellQueryDef,
        site: engine_schema::CellSite,
        remaining: &mut usize,
    ) -> Result<Option<CellCoord>, ()> {
        let Some(map) = self.map.as_ref() else {
            return Ok(None);
        };
        let Some(owner) = event.entity() else {
            return Ok(None);
        };
        let Some(origin) = self.position_slot(owner).map(Position::cell_floor) else {
            return Ok(None);
        };
        let filter = match query.resource_filter {
            CellResourceFilter::Present(id) => Some(id),
            CellResourceFilter::PresentAny => None,
            _ => return Err(()),
        };
        let mut best = None;
        let mut checked = 0;
        self.tile_resources.visit_populated_window(
            center,
            query.radius,
            filter,
            remaining,
            |cell| {
                checked += 1;
                if checked > query.max_candidates {
                    return false;
                }
                let dx = i64::from(cell.x) - i64::from(center.x);
                let dy = i64::from(cell.y) - i64::from(center.y);
                let d = dx * dx + dy * dy;
                if d == 0 && !query.include_center
                    || query.shape == CellQueryShape::Circle && d > i64::from(query.radius).pow(2)
                {
                    return true;
                }
                if self.query_candidate(cell, query)
                    && best.is_none_or(|(distance, _)| d < distance)
                {
                    best = Some((d, cell));
                }
                true
            },
        )?;
        let Some((d, field)) = best else {
            return Ok(None);
        };
        if checked > query.max_candidates
            || (site.keep_within > 0 && d <= i64::from(site.keep_within).pow(2))
        {
            return Ok(None);
        }
        let distance = |a: CellCoord, b: CellCoord| {
            (i64::from(a.x.abs_diff(b.x)).pow(2) + i64::from(a.y.abs_diff(b.y)).pow(2)).isqrt()
        };
        let origin_distance = distance(origin, field);
        let radius = i32::from(site.radius);
        let mut choice = None;
        let cost = self.rules.templates()[site.template.0 as usize]
            .footprint
            .len()
            .max(1);
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                spend(remaining)?;
                let Some((x, y)) = field.x.checked_add(dx).zip(field.y.checked_add(dy)) else {
                    continue;
                };
                let cell = CellCoord { x, y };
                if map.is_playable(cell) != Some(true)
                    || (site.min_gain > 0
                        && distance(cell, field) + i64::from(site.min_gain) >= origin_distance)
                {
                    continue;
                }
                let rank = (dx * dx + dy * dy, distance(cell, origin), y, x);
                if choice.is_some_and(|(r, _)| r <= rank) {
                    continue;
                }
                *remaining = remaining.checked_sub(cost).ok_or(())?;
                let Some(cells) = self.template_cells(site.template, cell) else {
                    continue;
                };
                if cells.iter().any(|&c| !self.tile_resources.is_empty_cell(c)) {
                    continue;
                }
                let Some(offset) = x.checked_sub(origin.x).zip(y.checked_sub(origin.y)) else {
                    continue;
                };
                if self
                    .transform_pose(
                        owner,
                        site.template,
                        offset,
                        engine_schema::TransformInherit::CONTENTS,
                    )
                    .is_some()
                {
                    choice = Some((rank, cell));
                }
            }
        }
        Ok(choice.map(|(_, cell)| cell))
    }

    fn query_candidate(&self, cell: CellCoord, query: CellQueryDef) -> bool {
        let Some(terrain) = self.map.as_ref().and_then(|m| m.cell(cell)) else {
            return false;
        };
        if !query.land_types.contains_code(terrain.land_type)
            || match query.blocked {
                CellBlockFilter::Any => false,
                CellBlockFilter::Yes => !terrain.blocked,
                CellBlockFilter::No => terrain.blocked,
            }
        {
            return false;
        }
        if query.occupancy != CellOccupancyFilter::Any {
            let occupied = self
                .actual_ground_occupants(cell)
                .into_iter()
                .any(|v| v.is_some())
                || !self.nonexclusive_cell_empty(cell);
            if occupied != (query.occupancy == CellOccupancyFilter::Occupied) {
                return false;
            }
        }
        true
    }
    pub(super) fn query_cells(
        &self,
        center: CellCoord,
        event: Event,
        query: CellQueryDef,
        remaining: &mut usize,
    ) -> Result<Vec<CellCoord>, ()> {
        if self.map.is_none() {
            return Ok(Vec::new());
        };
        if let Some(site) = query.site {
            return self
                .resource_site(center, event, query, site, remaining)
                .map(|v| v.into_iter().collect());
        }
        let radius = i64::from(query.radius);
        let width = (2 * radius + 1) as usize;
        let count = width * width;
        let limit = count.min(query.max_candidates as usize);
        let mut at = 0;
        let mut step = 1;
        if query.order == CellPlacementOrder::DeterministicRandom {
            let entropy = conditions::event_entropy(self.frame, event, query.seed);
            (at, step) =
                crate::cell_iteration::random_start_step(count, entropy, || spend(remaining))?;
        }
        let mut targets = Vec::new();
        for _ in 0..limit {
            spend(remaining)?;
            let dx = (at % width) as i64 - radius;
            let dy = (at / width) as i64 - radius;
            at = (at + step) % count;
            if (!query.include_center && dx == 0 && dy == 0)
                || (query.shape == CellQueryShape::Circle && dx * dx + dy * dy > radius * radius)
            {
                continue;
            }
            let (Ok(x), Ok(y)) = (
                i32::try_from(i64::from(center.x) + dx),
                i32::try_from(i64::from(center.y) + dy),
            ) else {
                continue;
            };
            let cell = CellCoord { x, y };
            if !self.query_candidate(cell, query) {
                continue;
            }
            let resource_matches = match query.resource_filter {
                CellResourceFilter::Any => true,
                CellResourceFilter::Empty => self.tile_resources.is_empty_cell(cell),
                CellResourceFilter::PresentAny => !self.tile_resources.is_empty_cell(cell),
                CellResourceFilter::Absent(id) => self.tile_resources.amount(cell, id).is_none(),
                CellResourceFilter::Present(id) => self.tile_resources.amount(cell, id).is_some(),
            };
            if !resource_matches {
                continue;
            }
            targets.push(cell);
            if targets.len() == query.max_targets as usize {
                break;
            }
        }
        Ok(targets)
    }
}
