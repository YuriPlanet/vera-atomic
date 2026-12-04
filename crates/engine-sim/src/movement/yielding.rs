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
    /// Stop a final Move only when its adjacent goal area is filled by idle allies.
    pub(super) fn should_settle_near_goal(&self, entity: SlotHandle) -> bool {
        if !self.is_alive_slot(entity) {
            return false;
        }
        let Some(unit) = self.movement.units.get(entity.slot) else {
            return false;
        };
        let Some(order) = unit.orders.front() else {
            return false;
        };
        if order.kind != OrderKind::Move
            || order.index + 1 != order.points.len()
            || unit.force_movement
            || unit.chase_destination.is_some()
            || unit.combat_target.is_some()
            || unit.projected_goal.is_some()
            || unit.reserved.is_some()
            || unit.request.is_some()
            || unit.retreat
        {
            return false;
        }
        let Some(current) = self
            .movement
            .anchors
            .get(entity.slot as usize)
            .and_then(Option::as_ref)
            .and_then(|anchor| anchor.cell)
        else {
            return false;
        };
        if self.entities.positions[entity.slot as usize] != straight::center(current) {
            return false;
        }
        let target = order.points[order.index];
        let dx = (i64::from(current.x) - i64::from(target.x)).abs();
        let dy = (i64::from(current.y) - i64::from(target.y)).abs();
        if dx.max(dy) != 1 {
            return false;
        }
        let Some(house) = self.owner_slot(entity) else {
            return false;
        };
        let Some(map) = self.map.as_ref() else {
            return false;
        };
        let Some(locomotor) = self
            .effective_ground_locomotor(entity)
            .ok()
            .flatten()
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
        else {
            return false;
        };
        if !straight::open_cross(
            map,
            current,
            target,
            locomotor.surfaces.0,
            &locomotor.speed_by_land,
            |_| false,
        ) {
            return false;
        }
        let stationary_ally = |cell| {
            if self.movement.occupancy.is_footprint(cell) {
                return false;
            }
            let Some(owner) = self.actual_ground_occupant(cell) else {
                return false;
            };
            let index = owner.slot as usize;
            owner != entity
                && self.house_setup[house.0 as usize].alliance
                    == self.house_setup[self.entities.owners[index].0 as usize].alliance
                && !self.movement.active.contains(index)
                && !self.movement.moved_this_frame.contains(index)
                && self.movement.units.get(owner.slot).is_none_or(can_yield)
                && self.can_relocate_topology(owner)
        };
        if !stationary_ally(target) {
            return false;
        }
        for (dx, dy) in [
            (1_i32, 0_i32),
            (0, 1),
            (-1, 0),
            (0, -1),
            (1, 1),
            (-1, 1),
            (-1, -1),
            (1, -1),
        ] {
            let Some((x, y)) = target.x.checked_add(dx).zip(target.y.checked_add(dy)) else {
                continue;
            };
            let cell = CellCoord { x, y };
            let terrain_open = |cell| {
                map.cell(cell)
                    .is_some_and(|terrain| terrain_allows(Some(locomotor), terrain))
            };
            if !map.can_cross_surfaces(target, cell, locomotor.surfaces.0)
                || !terrain_open(cell)
                || (dx != 0
                    && dy != 0
                    && (!terrain_open(CellCoord { x, y: target.y })
                        || !terrain_open(CellCoord { x: target.x, y })))
            {
                continue;
            }
            if cell != current && !stationary_ally(cell) {
                return false;
            }
        }
        true
    }
    /// Schedule an idle ally's one-cell sidestep after the current movement
    /// awards. The source remains occupied until travel completes, while the
    /// destination is reserved immediately. No other blocker is displaced.
    pub(crate) fn request_local_yield(
        &mut self,
        requester: SlotHandle,
        blocked: CellCoord,
        forbidden: &[CellCoord],
    ) -> bool {
        self.request_yield(requester, blocked, forbidden, None)
    }

    pub(super) fn request_directional_yield(
        &mut self,
        requester: SlotHandle,
        from: CellCoord,
        to: CellCoord,
        blocked: CellCoord,
        forbidden: &[CellCoord],
    ) -> bool {
        let direction = (
            i64::from(to.x) - i64::from(from.x),
            i64::from(to.y) - i64::from(from.y),
        );
        self.request_yield(requester, blocked, forbidden, Some(direction))
    }

    fn request_yield(
        &mut self,
        requester: SlotHandle,
        blocked: CellCoord,
        forbidden: &[CellCoord],
        direction: Option<(i64, i64)>,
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
        // Keep the original cardinal tie order for requests without a route.
        let mut directions = [
            (1_i32, 0_i32),
            (0, 1),
            (-1, 0),
            (0, -1),
            (1, 1),
            (-1, 1),
            (-1, -1),
            (1, -1),
        ];
        if let Some((forward_x, forward_y)) = direction {
            directions.sort_by_key(|&(dx, dy)| {
                let dot =
                    i128::from(dx) * i128::from(forward_x) + i128::from(dy) * i128::from(forward_y);
                // Comparing cos² avoids floating point. Diagonals have length² 2.
                dot * dot * if dx == 0 || dy == 0 { 2 } else { 1 }
            });
        }
        for (dx, dy) in directions {
            self.movement.work.yield_candidate_checks += 1;
            let Some((x, y)) = blocked.x.checked_add(dx).zip(blocked.y.checked_add(dy)) else {
                continue;
            };
            let cell = CellCoord { x, y };
            if forbidden.binary_search(&cell).is_err()
                && straight::open_cross(
                    map,
                    blocked,
                    cell,
                    locomotor.surfaces.0,
                    &locomotor.speed_by_land,
                    |candidate| self.movement.occupancy.owner(candidate).is_some(),
                )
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
        unit.projected_goal = None;
        unit.orders.pop_front();
        debug_assert!(unit.orders.is_empty() && unit.request.is_none());
        self.active.set(entity.slot as usize, false);
        true
    }
}
