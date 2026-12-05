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
    pub(super) fn resolve_cell_selector(
        &self,
        event: Event,
        selector: CellSelector,
        bound_target: Option<SlotHandle>,
    ) -> Option<CellCoord> {
        match selector {
            CellSelector::TargetCell => event.target_cell,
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

    pub(super) fn query_cells(
        &self,
        center: CellCoord,
        event: Event,
        query: CellQueryDef,
        remaining: &mut usize,
    ) -> Result<Vec<CellCoord>, ()> {
        let Some(map) = self.map.as_ref() else {
            return Ok(Vec::new());
        };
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
            let Some(terrain) = map.cell(cell) else {
                continue;
            };
            if !query.land_types.contains_code(terrain.land_type)
                || match query.blocked {
                    CellBlockFilter::Any => false,
                    CellBlockFilter::Yes => !terrain.blocked,
                    CellBlockFilter::No => terrain.blocked,
                }
            {
                continue;
            }
            if query.occupancy != CellOccupancyFilter::Any {
                let occupied = self
                    .actual_ground_occupants(cell)
                    .into_iter()
                    .any(|v| v.is_some())
                    || !self.nonexclusive_cell_empty(cell);
                if occupied != (query.occupancy == CellOccupancyFilter::Occupied) {
                    continue;
                }
            }
            let resource_matches = match query.resource_filter {
                CellResourceFilter::Any => true,
                CellResourceFilter::Empty => self.tile_resources.is_empty_cell(cell),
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
