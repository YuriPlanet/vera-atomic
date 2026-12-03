// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const MAX_YIELD_MODIFIER_WORK: usize = 65_536;

fn can_yield(unit: &Unit) -> bool {
    unit.orders.is_empty()
        && unit.path.is_empty()
        && unit.request.is_none()
        && unit.reserved.is_none()
}

impl Sim {
    /// Schedule an idle ally's one-cell sidestep after the current movement
    /// awards. The source remains occupied until travel completes, while the
    /// destination is reserved immediately. No other blocker is displaced.
    pub(crate) fn request_local_yield(
        &mut self,
        requester: SlotHandle,
        blocked: CellCoord,
        forbidden: &[CellCoord],
    ) -> bool {
        self.movement.work.yield_requests += 1;
        let Some(entity) = self.movement.occupancy.owner(blocked) else {
            return false;
        };
        let Some(house) = self.owner_slot(requester) else {
            return false;
        };
        let i = entity.slot as usize;
        if entity == requester
            || !self.is_alive_slot(entity)
            || self.house_setup[house.0 as usize].alliance
                != self.house_setup[self.entities.owners[i].0 as usize].alliance
            || self.movement.active.contains(i)
            || self.movement.moved_this_frame.contains(i)
            || self
                .movement
                .units
                .get(entity.slot)
                .is_some_and(|unit| !can_yield(unit))
            || !self.can_relocate_topology(entity)
            || self
                .movement
                .anchors
                .get(i)
                .and_then(Option::as_ref)
                .and_then(|a| a.cell)
                != Some(blocked)
            || self
                .spatial_pose_slot(entity)
                .is_none_or(|pose| pose.layer != Layer::Ground || pose.surface_id != 0)
        {
            return false;
        }
        let Some(locomotor) = self
            .effective_ground_locomotor(entity)
            .ok()
            .flatten()
            .map(|id| &self.rules.locomotors[id.0 as usize])
        else {
            return false;
        };
        if !is_ground_mode(locomotor.mode) {
            return false;
        }
        let speed = locomotor.speed.unwrap_or(0);
        let Some(map) = self.map.as_ref() else {
            return false;
        };
        let mut destination = None;
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            self.movement.work.yield_candidate_checks += 1;
            let Some((x, y)) = blocked.x.checked_add(dx).zip(blocked.y.checked_add(dy)) else {
                continue;
            };
            let cell = CellCoord { x, y };
            if forbidden.binary_search(&cell).is_err()
                && map.can_cross_surfaces(blocked, cell, locomotor.surfaces.0)
                && map.cell(cell).is_some_and(|terrain| {
                    locomotor
                        .speed_by_land
                        .get(terrain.land_type as usize)
                        .is_some_and(|speed| *speed > 0)
                })
                && self.movement.occupancy.owner(cell).is_none()
            {
                destination = Some(cell);
                break;
            }
        }
        let Some(destination) = destination else {
            return false;
        };
        let available = MAX_YIELD_MODIFIER_WORK - self.movement.work.yield_modifier_checks;
        let mut remaining = available;
        let factor = self.combined_modifier_bounded(
            entity,
            engine_schema::ModifierKind::MoveSpeed,
            &mut remaining,
        );
        self.movement.work.yield_modifier_checks += available - remaining;
        let Ok(factor) = factor else {
            self.movement.work.yield_modifier_budget_exhausted = true;
            return false;
        };
        if (i128::from(speed) * i128::from(factor)) >> 32 <= 0 {
            return false;
        }
        if self.movement.units.get(entity.slot).is_none() {
            self.movement.units.insert(entity.slot, Unit::default());
        }
        let unit = self.movement.units.get_mut(entity.slot).unwrap();
        debug_assert!(can_yield(unit));
        unit.path.push_back(destination);
        unit.orders.push_back(Order {
            points: vec![destination],
            kind: OrderKind::YieldPending,
            index: 0,
        });
        unit.reserved = Some(destination);
        self.movement.occupancy.insert(destination, entity);
        self.movement.active.set(i, true);
        self.movement.work.yields_awarded += 1;
        true
    }
}

impl Movement {
    /// Release an unstarted synthetic movement without disturbing a unit that
    /// has already begun travelling between its two reserved cells.
    pub(super) fn cancel_pending_yield(&mut self, entity: SlotHandle) -> bool {
        let Some(unit) = self.units.get_mut(entity.slot) else {
            return false;
        };
        if !unit
            .orders
            .front()
            .is_some_and(|order| order.kind == OrderKind::YieldPending)
        {
            return false;
        }
        let destination = unit
            .reserved
            .take()
            .expect("pending yield has a reservation");
        self.occupancy.remove(destination, entity);
        unit.path.clear();
        unit.straight = false;
        unit.orders.pop_front();
        debug_assert!(unit.orders.is_empty() && unit.request.is_none());
        self.active.set(entity.slot as usize, false);
        true
    }
}
