// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse, bounded movement reactions to weapon-system observations.
mod forced;
#[cfg(test)]
mod tests;

use super::*;
const COMBAT_WORK_PER_FRAME: usize = 65_536;
const COMBAT_WORK_PER_ENTITY: usize = 2_048;

impl Sim {
    pub(crate) fn presentation_combat_target(&self, entity: SlotHandle) -> Option<SlotHandle> {
        self.movement
            .units
            .get(entity.slot)?
            .combat_target
            .filter(|&target| self.is_alive_slot(target))
    }
    /// Reuse guard planning after actual hostile damage. This adds no new
    /// gameplay state or tuning key: weapon filters and guard range already
    /// serve targeting, pursuit and return-to-post for other orders.
    pub(crate) fn retaliate_after_damage(&mut self, victim: SlotHandle, source: SlotHandle) {
        if !self.is_alive_slot(victim)
            || !self.is_alive_slot(source)
            || victim == source
            || !self.hostile_attack_pair(victim, source)
            || self.force_attack_target(victim).is_some()
        {
            return;
        }
        let Some(house) = self.owner_slot(victim) else {
            return;
        };
        if !self.movement_actor_valid(house, victim) {
            return;
        }
        let unit = self.movement.units.get(victim.slot);
        let guard = unit
            .and_then(|unit| unit.orders.front())
            .is_some_and(|order| order.kind == OrderKind::Guard);
        if !guard && unit.is_some_and(|unit| !unit.orders.is_empty() || unit.reserved.is_some()) {
            return;
        }
        let Some(post) = unit
            .and_then(|unit| unit.orders.front())
            .filter(|order| order.kind == OrderKind::Guard)
            .map(|order| order.points[order.index])
            .or_else(|| {
                self.movement.anchors[victim.slot as usize]
                    .as_ref()
                    .and_then(|anchor| anchor.cell())
            })
        else {
            return;
        };
        let mut budget = COMBAT_WORK_PER_ENTITY;
        let Some(origin) = self.spatial_pose_slot(victim) else {
            return;
        };
        let Ok(Some((_, target))) = self.weapon_contact_pose(origin, source, &mut budget) else {
            return;
        };
        if self.combat_move_target_valid(victim, source, &mut budget, false) != Ok(true)
            || self.within_guard_area(victim, post, target, &mut budget) != Ok(true)
        {
            return;
        }
        if !guard {
            self.install_movement_order(victim, vec![post], false, OrderKind::Guard);
        }
        if let Some(unit) = self.movement.units.get_mut(victim.slot) {
            unit.combat_target = Some(source);
        }
    }

    pub(crate) fn issue_attack_move(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        target: CellCoord,
        append: bool,
    ) {
        if self.issue_movement_kind(house, entities, &[target], append, OrderKind::AttackMove) {
            self.cancel_gather(entities);
        }
    }

    pub(crate) fn issue_guard(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        target: Option<CellCoord>,
    ) {
        if let Some(target) = target {
            if self.issue_movement_kind(house, entities, &[target], false, OrderKind::Guard) {
                self.cancel_gather(entities);
            }
            return;
        }
        if self.map.is_none() || house.0 as usize >= self.houses.len() || entities.is_empty() {
            self.reject_move();
            return;
        }
        let mut sorted = entities.to_vec();
        sorted.sort_unstable();
        if sorted.windows(2).any(|w| w[0] == w[1])
            || sorted
                .iter()
                .any(|&entity| !self.movement_actor_valid(house, entity))
        {
            self.reject_move();
            return;
        }
        self.cancel_gather(&sorted);
        for entity in sorted {
            let anchor = self.movement.anchors[entity.slot as usize]
                .as_ref()
                .and_then(|anchor| anchor.cell())
                .expect("validated ground anchor");
            let post = self
                .movement
                .units
                .get(entity.slot)
                .and_then(|unit| unit.reserved_cell())
                .unwrap_or(anchor);
            self.install_movement_order(entity, vec![post], false, OrderKind::Guard);
        }
        self.movement.work.orders_accepted += 1;
    }

    pub(crate) fn issue_stop(&mut self, house: HouseId, entities: &[SlotHandle]) {
        if house.0 as usize >= self.houses.len() || entities.is_empty() {
            self.reject_move();
            return;
        }
        let mut sorted = entities.to_vec();
        sorted.sort_unstable();
        if sorted.windows(2).any(|w| w[0] == w[1])
            || sorted.iter().any(|&entity| {
                !self.is_alive_slot(entity) || self.owner_slot(entity) != Some(house)
            })
        {
            self.reject_move();
            return;
        }
        self.cancel_gather(&sorted);
        for entity in sorted {
            self.clear_force_attack(entity);
            self.cancel_combat_movement(entity);
        }
        self.movement.work.orders_accepted += 1;
    }

    /// Cancel movement without changing authorization or emitting diagnostics.
    pub(crate) fn cancel_combat_movement(&mut self, entity: SlotHandle) {
        self.movement.cancel_pending_yield(entity);
        self.movement.combat.set(entity.slot as usize, false);
        let anchor = self
            .movement
            .anchors
            .get(entity.slot as usize)
            .and_then(Option::as_ref)
            .and_then(|anchor| anchor.cell());
        let Some(&position) = self.entities.positions.get(entity.slot as usize) else {
            return;
        };
        let Some(unit) = self.movement.units.get_mut(entity.slot) else {
            return;
        };
        let recenter =
            (unit.straight && unit.chase_destination.is_some() && unit.reserved.is_none())
                .then_some(anchor)
                .flatten()
                .filter(|&cell| position != straight::center(cell));
        if let Some(request) = unit.request.take() {
            self.movement.requests.remove(&request);
        }
        unit.orders.clear();
        unit.projected_goal = None;
        unit.combat_target = None;
        unit.combat_paused = false;
        unit.force_movement = false;
        unit.guard_retry_at = None;
        unit.chase_destination = None;
        unit.chase_candidate_target = None;
        unit.chase_attempt = 0;
        unit.retries = 0;
        unit.replans = 0;
        unit.straight = false;
        if let Some(cell) = unit.reserved_cell().or(recenter) {
            if unit.reserved.is_some() {
                unit.path.truncate(1);
            } else {
                unit.path.clear();
                unit.path.push_back(cell);
                unit.straight = true;
            }
            unit.orders.push_back(Order {
                points: vec![cell],
                kind: OrderKind::Stopping,
                index: 0,
                forward_yield_used: false,
            });
            self.movement.active.set(entity.slot as usize, true);
        } else {
            unit.path.clear();
            self.movement.active.set(entity.slot as usize, false);
        }
    }

    /// Weapon observations are recorded after movement and take effect next frame.
    pub(crate) fn combat_move_enabled(&self, entity: SlotHandle) -> bool {
        self.is_alive_slot(entity)
            && self.movement.combat.contains(entity.slot as usize)
            && self
                .movement
                .units
                .get(entity.slot)
                .is_some_and(|unit| !unit.force_movement)
    }

    /// Register bounded pursuit only for a live movable shooter.
    pub(crate) fn force_movement_start(&mut self, entity: SlotHandle) {
        if !self.is_alive_slot(entity) || !self.can_move_topology(entity) {
            return;
        }
        let Some(anchor) = self
            .movement
            .anchors
            .get(entity.slot as usize)
            .and_then(Option::as_ref)
            .and_then(|anchor| anchor.cell())
        else {
            return;
        };
        let locomotor = self.effective_ground_locomotor(entity).ok().flatten();
        if !locomotor.is_some_and(|id| is_ground_mode(self.rules.locomotors[id.0 as usize].mode)) {
            return;
        }
        if self.movement.units.get(entity.slot).is_none() {
            self.movement.units.insert(entity.slot, Unit::default());
        }
        let unit = self
            .movement
            .units
            .get_mut(entity.slot)
            .expect("movement unit");
        if unit.orders.is_empty() {
            unit.orders.push_back(Order {
                points: vec![anchor],
                kind: OrderKind::ForceHold,
                index: 0,
                forward_yield_used: false,
            });
        }
        unit.force_movement = true;
        unit.combat_target = None;
        self.movement.combat.set(entity.slot as usize, true);
    }

    /// Drop temporary pursuit and restore the previous ordered destination.
    pub(crate) fn force_movement_end(&mut self, entity: SlotHandle) {
        let Some(unit) = self.movement.units.get_mut(entity.slot) else {
            return;
        };
        if !unit.force_movement {
            return;
        }
        unit.force_movement = false;
        let synthetic = unit.orders.is_empty()
            || unit
                .orders
                .front()
                .is_some_and(|order| order.kind == OrderKind::ForceHold);
        if synthetic {
            self.cancel_combat_movement(entity);
            return;
        }
        self.set_combat_paused(entity, false);
        self.set_temporary_destination(entity, None);
        let unit = self.movement.units.get(entity.slot).expect("movement unit");
        let armed = !self.rules.templates()
            [self.entities.templates[entity.slot as usize].0 as usize]
            .weapon_slots
            .is_empty();
        self.movement.combat.set(
            entity.slot as usize,
            unit.orders.front().is_some_and(|order| {
                order.kind == OrderKind::Guard || (armed && order.kind == OrderKind::AttackMove)
            }),
        );
    }

    /// A failed weapon budget must not call this method. Guard keeps its last
    /// target outside weapon range until the bounded pursuit check rejects it.
    pub(crate) fn combat_move_observe(&mut self, entity: SlotHandle, target: Option<SlotHandle>) {
        if !self.combat_move_enabled(entity) {
            return;
        }
        let Some(unit) = self.movement.units.get_mut(entity.slot) else {
            return;
        };
        if target.is_some()
            || unit
                .orders
                .front()
                .is_none_or(|order| order.kind != OrderKind::Guard)
        {
            unit.combat_target = target;
        }
    }

    pub(super) fn update_combat_movement(&mut self) {
        let mut slots = std::mem::take(&mut self.movement.combat_slots);
        let start = self
            .movement
            .combat_cursor
            .map_or(0, |slot| slot as usize + 1);
        slots.extend(
            self.movement
                .combat
                .iter_from(start)
                .chain(
                    self.movement
                        .combat
                        .iter_from(0)
                        .take_while(|&slot| slot < start),
                )
                .map(|slot| slot as u32),
        );
        let mut remaining = COMBAT_WORK_PER_FRAME;
        for &slot in &slots {
            if remaining == 0 {
                self.movement.diagnostics.push(MovementDiagnostic {
                    frame: self.frame,
                    entity: None,
                    kind: MovementDiagnosticKind::CombatBudget,
                });
                break;
            }
            remaining -= 1;
            let entity = SlotHandle {
                slot,
                generation: self.entities.generations[slot as usize],
            };
            self.movement.combat_cursor = Some(slot);
            let Some(unit) = self.movement.units.get(slot) else {
                continue;
            };
            if unit.force_movement {
                self.update_force_movement(entity, &mut remaining);
                continue;
            }
            let Some(order) = unit.orders.front() else {
                continue;
            };
            let kind = order.kind;
            let target = unit.combat_target;
            let post = order.points[order.index];
            let Some(target) = target else {
                self.set_combat_paused(entity, false);
                if kind == OrderKind::Guard {
                    self.set_temporary_destination(entity, None);
                }
                if kind == OrderKind::Guard {
                    self.retry_combat_path(entity);
                }
                continue;
            };
            if !self.is_alive_slot(target) || self.spatial_pose_slot(target).is_none() {
                self.clear_combat_target(entity, kind);
                continue;
            }
            let allowance = remaining.min(COMBAT_WORK_PER_ENTITY);
            let mut budget = allowance;
            let valid = self.combat_move_target_valid(
                entity,
                target,
                &mut budget,
                kind == OrderKind::AttackMove,
            );
            remaining -= allowance - budget;
            let Ok(valid) = valid else {
                self.movement.diagnostics.push(MovementDiagnostic {
                    frame: self.frame,
                    entity: self.registry.id(entity),
                    kind: MovementDiagnosticKind::CombatBudget,
                });
                continue;
            };
            if !valid {
                self.clear_combat_target(entity, kind);
                continue;
            }
            if kind == OrderKind::AttackMove {
                self.set_combat_paused(entity, true);
                continue;
            }
            let Some(origin) = self.spatial_pose_slot(entity) else {
                continue;
            };
            let allowance = remaining.min(COMBAT_WORK_PER_ENTITY);
            let mut budget = allowance;
            let contact = self.weapon_contact_pose(origin, target, &mut budget);
            remaining -= allowance - budget;
            let target_cell = match contact {
                Ok(Some((_, cell))) => cell,
                Ok(None) => {
                    self.clear_combat_target(entity, kind);
                    continue;
                }
                Err(()) => {
                    self.movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: self.registry.id(entity),
                        kind: MovementDiagnosticKind::CombatBudget,
                    });
                    continue;
                }
            };
            let allowance = remaining.min(COMBAT_WORK_PER_ENTITY);
            let mut budget = allowance;
            let within_area = self.within_guard_area(entity, post, target_cell, &mut budget);
            remaining -= allowance - budget;
            match within_area {
                Ok(true) => {}
                Ok(false) => {
                    self.clear_combat_target(entity, kind);
                    continue;
                }
                Err(()) => {
                    self.movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: self.registry.id(entity),
                        kind: MovementDiagnosticKind::CombatBudget,
                    });
                    continue;
                }
            }
            let allowance = remaining.min(COMBAT_WORK_PER_ENTITY);
            let mut budget = allowance;
            let in_range = self.combat_move_target_valid(entity, target, &mut budget, true);
            remaining -= allowance - budget;
            match in_range {
                Ok(true) => self.set_combat_paused(entity, true),
                Ok(false) => {
                    self.set_combat_paused(entity, false);
                    if let Some(destination) = self.chase_cell(entity, target_cell, false) {
                        self.set_temporary_destination(entity, Some(destination));
                        self.retry_combat_path(entity);
                    } else {
                        self.set_combat_paused(entity, true);
                    }
                }
                Err(()) => self.movement.diagnostics.push(MovementDiagnostic {
                    frame: self.frame,
                    entity: self.registry.id(entity),
                    kind: MovementDiagnosticKind::CombatBudget,
                }),
            }
        }
        slots.clear();
        self.movement.combat_slots = slots;
    }

    fn retry_combat_path(&mut self, entity: SlotHandle) {
        let Some(unit) = self.movement.units.get_mut(entity.slot) else {
            return;
        };
        if !unit.guard_retry_at.is_some_and(|due| due <= self.frame) {
            return;
        }
        unit.guard_retry_at = None;
        if unit.request.is_none() && unit.path.is_empty() && unit.reserved.is_none() {
            let request = (self.frame, entity);
            unit.request = Some(request);
            self.movement.requests.insert(request);
            self.movement.active.set(entity.slot as usize, true);
        }
    }

    fn within_guard_area(
        &self,
        entity: SlotHandle,
        post: CellCoord,
        target: CellCoord,
        remaining: &mut usize,
    ) -> Result<bool, ()> {
        let template =
            &self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize];
        *remaining = remaining
            .checked_sub(template.weapon_slots.len())
            .ok_or(())?;
        let base = template
            .weapon_slots
            .iter()
            .filter_map(|id| self.rules.weapon_slots.get(id.0 as usize)?.search_area)
            .map(|area| area.radius)
            .max()
            .unwrap_or(0);
        let factor =
            self.combined_modifier_bounded(entity, engine_schema::ModifierKind::Range, remaining)?;
        let radius = ((i128::from(base) * i128::from(factor)) >> 32)
            .clamp(0, i128::from(crate::area_effects::MAX_RADIUS));
        let dx = i128::from(target.x) - i128::from(post.x);
        let dy = i128::from(target.y) - i128::from(post.y);
        let Some(distance) = dx
            .checked_mul(dx)
            .and_then(|x| dy.checked_mul(dy).and_then(|y| x.checked_add(y)))
            .and_then(|value| value.checked_mul(1_i128 << 64))
        else {
            return Ok(false);
        };
        Ok(distance <= radius * radius)
    }

    fn chase_cell(
        &mut self,
        entity: SlotHandle,
        target: CellCoord,
        include_center: bool,
    ) -> Option<CellCoord> {
        let map = self.map.as_ref()?;
        let locomotor = match self.effective_ground_locomotor(entity) {
            Ok(Some(id)) => Some(self.rules.locomotors.get(id.0 as usize)?),
            Ok(None) => None,
            Err(()) => return None,
        };
        let current = self
            .movement
            .anchors
            .get(entity.slot as usize)?
            .as_ref()?
            .cell()?;
        let access = self.ground_access(entity);
        let nonexclusive = self.movement.anchors[entity.slot as usize]
            .as_ref()
            .is_some_and(|anchor| anchor.nonexclusive);
        let occupancy = &self.movement.occupancy;
        let available = |cell| {
            if nonexclusive {
                return true;
            }
            let mut snapshot = occupancy.snapshot(cell);
            snapshot.exclude(entity);
            snapshot.select(access, None).is_some()
        };
        let unit = self.movement.units.get_mut(entity.slot)?;
        let same_target = unit.chase_candidate_target == Some((target, include_center));
        if same_target
            && unit.guard_retry_at.is_none()
            && let Some(destination) = unit.chase_destination
            && unit.effective_path_goal(destination) != current
            && map
                .cell(destination)
                .is_some_and(|cell| super::terrain_allows(locomotor, cell))
            && available(destination)
        {
            return Some(destination);
        }
        if unit.chase_candidate_target != Some((target, include_center)) {
            unit.chase_candidate_target = Some((target, include_center));
            unit.chase_attempt = 0;
            if unit.guard_retry_at.is_some() {
                unit.guard_retry_at = Some(self.frame);
            }
        }
        if unit
            .chase_destination
            .is_some_and(|destination| unit.effective_path_goal(destination) == current)
            && !self.movement.active.contains(entity.slot as usize)
            && unit.guard_retry_at.is_none()
        {
            unit.chase_attempt = unit.chase_attempt.wrapping_add(1);
            unit.guard_retry_at = Some(self.frame.saturating_add(u64::from(RETRY_LIMIT)));
        }
        if unit.guard_retry_at.is_some_and(|due| due > self.frame) {
            return unit.chase_destination.filter(|&destination| {
                map.cell(destination)
                    .is_some_and(|cell| super::terrain_allows(locomotor, cell))
                    && available(destination)
            });
        }
        let mut candidates = [(0_u8, 0_u64, 0_i32, 0_i32, target); 5];
        let mut count = 0;
        for (dx, dy, priority) in [(0, 0, 0), (1, 0, 1), (0, 1, 1), (-1, 0, 1), (0, -1, 1)] {
            if priority == 0 && !include_center {
                continue;
            }
            if let (Some(x), Some(y)) = (target.x.checked_add(dx), target.y.checked_add(dy)) {
                let cell = CellCoord { x, y };
                if map
                    .cell(cell)
                    .is_some_and(|c| super::terrain_allows(locomotor, c))
                    && available(cell)
                {
                    candidates[count] = (
                        priority,
                        i64::from(cell.x).abs_diff(i64::from(current.x))
                            + i64::from(cell.y).abs_diff(i64::from(current.y)),
                        cell.y,
                        cell.x,
                        cell,
                    );
                    count += 1;
                }
            }
        }
        if count == 0 {
            unit.chase_candidate_target = None;
            unit.chase_attempt = 0;
            return None;
        }
        candidates[..count]
            .sort_unstable_by_key(|&(priority, distance, y, x, _)| (priority, distance, y, x));
        Some(candidates[unit.chase_attempt as usize % count].4)
    }

    fn clear_combat_target(&mut self, entity: SlotHandle, kind: OrderKind) {
        if let Some(unit) = self.movement.units.get_mut(entity.slot) {
            unit.combat_target = None;
        }
        self.set_combat_paused(entity, false);
        if kind == OrderKind::Guard {
            self.set_temporary_destination(entity, None);
        }
    }

    fn set_combat_paused(&mut self, entity: SlotHandle, paused: bool) {
        let Some(unit) = self.movement.units.get_mut(entity.slot) else {
            return;
        };
        unit.combat_paused = paused;
        if paused && let Some(request) = unit.request.take() {
            self.movement.requests.remove(&request);
        }
        if !paused
            && unit.request.is_none()
            && unit.path.is_empty()
            && self.movement.active.contains(entity.slot as usize)
            && (unit.chase_destination.is_some() || !unit.orders.is_empty())
        {
            let request = (self.frame, entity);
            unit.request = Some(request);
            self.movement.requests.insert(request);
        }
    }

    /// Change only the temporary path destination; preserve the player's order.
    pub(crate) fn set_temporary_destination(
        &mut self,
        entity: SlotHandle,
        destination: Option<CellCoord>,
    ) {
        if self.movement.units.get(entity.slot).is_some_and(|unit| {
            unit.orders.is_empty() && !unit.force_movement && destination.is_none()
        }) {
            self.cancel_combat_movement(entity);
            return;
        }
        let anchor = self
            .movement
            .anchors
            .get(entity.slot as usize)
            .and_then(Option::as_ref)
            .and_then(|anchor| anchor.cell());
        let Some(unit) = self.movement.units.get_mut(entity.slot) else {
            return;
        };
        if unit.orders.is_empty() && unit.force_movement {
            let Some(anchor) = anchor else {
                return;
            };
            unit.orders.push_back(Order {
                points: vec![anchor],
                kind: OrderKind::ForceHold,
                index: 0,
                forward_yield_used: false,
            });
        }
        if unit.orders.is_empty() && destination.is_none() {
            return;
        }
        if destination.is_none() {
            unit.chase_candidate_target = None;
            unit.chase_attempt = 0;
        }
        if unit.chase_destination == destination {
            return;
        }
        unit.chase_destination = destination;
        unit.projected_goal = None;
        unit.guard_retry_at = None;
        if let Some(request) = unit.request.take() {
            self.movement.requests.remove(&request);
        }
        unit.straight = false;
        if unit.reserved.is_some() {
            unit.path.truncate(1);
        } else {
            unit.path.clear();
        }
        unit.retries = 0;
        unit.replans = 0;
        self.movement.active.set(entity.slot as usize, true);
        if unit.path.is_empty() && !unit.combat_paused {
            let request = (self.frame, entity);
            unit.request = Some(request);
            self.movement.requests.insert(request);
        }
    }
}
