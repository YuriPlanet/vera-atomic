// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse, bounded movement reactions to weapon-system observations.
use super::*;
const COMBAT_WORK_PER_FRAME: usize = 65_536;
const COMBAT_WORK_PER_ENTITY: usize = 2_048;

impl Sim {
    pub(crate) fn issue_attack_move(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        target: CellCoord,
        append: bool,
    ) {
        self.issue_movement_kind(house, entities, &[target], append, OrderKind::AttackMove);
    }

    pub(crate) fn issue_guard(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        target: Option<CellCoord>,
    ) {
        if let Some(target) = target {
            self.issue_movement_kind(house, entities, &[target], false, OrderKind::Guard);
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
        for entity in sorted {
            let anchor = self.movement.anchors[entity.slot as usize]
                .as_ref()
                .and_then(|anchor| anchor.cell)
                .expect("validated ground anchor");
            let post = self
                .movement
                .units
                .get(entity.slot)
                .and_then(|unit| unit.reserved)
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
        let Some(unit) = self.movement.units.get_mut(entity.slot) else {
            return;
        };
        if let Some(request) = unit.request.take() {
            self.movement.requests.remove(&request);
        }
        unit.orders.clear();
        unit.combat_target = None;
        unit.combat_paused = false;
        unit.force_movement = false;
        unit.guard_retry_at = None;
        unit.chase_destination = None;
        unit.chase_candidate_target = None;
        unit.chase_attempt = 0;
        unit.retries = 0;
        unit.replans = 0;
        if let Some(cell) = unit.reserved {
            unit.path.truncate(1);
            unit.orders.push_back(Order {
                points: vec![cell],
                kind: OrderKind::Stopping,
                index: 0,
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
            .and_then(|anchor| anchor.cell)
        else {
            return;
        };
        let locomotor = self.rules.templates()
            [self.entities.templates[entity.slot as usize].0 as usize]
            .locomotor;
        if !locomotor.is_some_and(|id| {
            self.rules.locomotors[id.0 as usize].mode
                == Some(engine_schema::LocomotorMode::GroundTrack)
        }) {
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
            let target_cell = self
                .position_slot(target)
                .expect("validated target")
                .cell_floor();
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

    fn update_force_movement(&mut self, entity: SlotHandle, remaining: &mut usize) {
        let Some(target) = self.force_attack_target(entity) else {
            self.force_movement_end(entity);
            return;
        };
        if matches!(target, crate::weapons::ForceTarget::HostileEntity(_))
            && !self.ordered_attack_target_valid(entity, target)
        {
            self.clear_force_attack(entity);
            return;
        }
        let target_cell = match target {
            crate::weapons::ForceTarget::Entity(target)
            | crate::weapons::ForceTarget::HostileEntity(target) => {
                if !self.is_alive_slot(target) || self.spatial_pose_slot(target).is_none() {
                    self.clear_force_attack(entity);
                    return;
                }
                self.position_slot(target)
                    .expect("validated target")
                    .cell_floor()
            }
            crate::weapons::ForceTarget::Cell(cell) => cell,
        };
        let allowance = (*remaining).min(COMBAT_WORK_PER_ENTITY);
        let mut budget = allowance;
        let valid = self.force_target_valid(entity, target, &mut budget, false);
        *remaining -= allowance - budget;
        match valid {
            Ok(false) => {
                // An authored condition may become valid later; retain the order,
                // but do not pursue a target that is currently ineligible.
                self.set_combat_paused(entity, false);
                self.set_temporary_destination(entity, None);
                return;
            }
            Err(()) => {
                self.movement.diagnostics.push(MovementDiagnostic {
                    frame: self.frame,
                    entity: self.registry.id(entity),
                    kind: MovementDiagnosticKind::CombatBudget,
                });
                return;
            }
            Ok(true) => {}
        }
        let allowance = (*remaining).min(COMBAT_WORK_PER_ENTITY);
        let mut budget = allowance;
        let in_range = self.force_target_valid(entity, target, &mut budget, true);
        *remaining -= allowance - budget;
        match in_range {
            Ok(true) => self.set_combat_paused(entity, true),
            Ok(false) => {
                self.set_combat_paused(entity, false);
                let destination = self.chase_cell(
                    entity,
                    target_cell,
                    matches!(target, crate::weapons::ForceTarget::Cell(_)),
                );
                if let Some(cell) = destination {
                    self.set_temporary_destination(entity, Some(cell));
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

    fn force_target_valid(
        &self,
        entity: SlotHandle,
        target: crate::weapons::ForceTarget,
        budget: &mut usize,
        require_range: bool,
    ) -> Result<bool, ()> {
        match target {
            crate::weapons::ForceTarget::Entity(target) => {
                self.force_attack_entity_valid(entity, target, budget, require_range)
            }
            crate::weapons::ForceTarget::HostileEntity(target) => {
                self.combat_move_target_valid(entity, target, budget, require_range)
            }
            crate::weapons::ForceTarget::Cell(cell) => {
                self.force_attack_cell_valid(entity, cell, budget, require_range)
            }
        }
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
        let current = self
            .movement
            .anchors
            .get(entity.slot as usize)?
            .as_ref()?
            .cell?;
        let unit = self.movement.units.get_mut(entity.slot)?;
        let same_target = unit.chase_candidate_target == Some((target, include_center));
        if same_target
            && unit.guard_retry_at.is_none()
            && let Some(destination) = unit.chase_destination
            && destination != current
            && map.cell(destination).is_some_and(|cell| !cell.blocked)
            && self
                .movement
                .occupancy
                .owner(destination)
                .is_none_or(|owner| owner == entity)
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
        if unit.chase_destination == Some(current)
            && !self.movement.active.contains(entity.slot as usize)
            && unit.guard_retry_at.is_none()
        {
            unit.chase_attempt = unit.chase_attempt.wrapping_add(1);
            unit.guard_retry_at = Some(self.frame.saturating_add(u64::from(RETRY_LIMIT)));
        }
        if unit.guard_retry_at.is_some_and(|due| due > self.frame) {
            return unit.chase_destination;
        }
        let mut candidates = [(0_u8, 0_u64, 0_i32, 0_i32, target); 5];
        let mut count = 0;
        for (dx, dy, priority) in [(0, 0, 0), (1, 0, 1), (0, 1, 1), (-1, 0, 1), (0, -1, 1)] {
            if priority == 0 && !include_center {
                continue;
            }
            if let (Some(x), Some(y)) = (target.x.checked_add(dx), target.y.checked_add(dy)) {
                let cell = CellCoord { x, y };
                if map.cell(cell).is_some_and(|c| !c.blocked)
                    && self
                        .movement
                        .occupancy
                        .owner(cell)
                        .is_none_or(|owner| owner == entity)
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
            .and_then(|anchor| anchor.cell);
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
        unit.guard_retry_at = None;
        if let Some(request) = unit.request.take() {
            self.movement.requests.remove(&request);
        }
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
