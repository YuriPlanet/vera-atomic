// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(in crate::motion::movement) fn update_combat_movement(&mut self) {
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
                    if !self
                        .weapons
                        .template_has_weapon(self.entities.templates[slot as usize])
                        && self.resume_idle_guard(entity)
                    {
                        continue;
                    }
                    self.set_temporary_destination(entity, None);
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
            let guard = kind == OrderKind::Guard;
            let stop_in_range = !guard && !self.pursues_contact(entity);
            let valid = self.combat_move_target_valid(entity, target, &mut budget, stop_in_range);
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
            if stop_in_range {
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
            let within_area = if guard {
                self.within_guard_area(entity, post, target_cell, &mut budget)
            } else {
                Ok(true)
            };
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

    pub(super) fn retry_combat_path(&mut self, entity: SlotHandle) {
        let Some(unit) = self.movement.units.get_mut(entity.slot) else {
            return;
        };
        if !unit.guard_retry_at.is_some_and(|due| due <= self.frame) {
            return;
        }
        unit.guard_retry_at = None;
        if unit.request.is_none() && unit.path.is_empty() && unit.reserved().is_none() {
            let request = (self.frame, entity);
            unit.request = Some(request);
            self.movement.requests.insert(request);
            self.movement.active.set(entity.slot as usize, true);
        }
    }

    pub(super) fn within_guard_area(
        &self,
        entity: SlotHandle,
        post: CellCoord,
        target: CellCoord,
        remaining: &mut usize,
    ) -> Result<bool, ()> {
        let template =
            &self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize];
        *remaining = remaining.checked_sub(template.abilities.len()).ok_or(())?;
        let base = crate::weapons::weapon_abilities(&self.rules, template)
            .filter_map(|(_, ability)| self.rules.search_areas.get(ability.search_area?.0 as usize))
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

    pub(super) fn chase_cell(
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
            unit.guard_retry_at = Some(
                self.frame
                    .saturating_add(u64::from(self.rules.pathfinding.path_delay)),
            );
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

    pub(super) fn clear_combat_target(&mut self, entity: SlotHandle, kind: OrderKind) {
        if let Some(unit) = self.movement.units.get_mut(entity.slot) {
            unit.combat_target = None;
        }
        self.set_combat_paused(entity, false);
        if kind == OrderKind::Guard || self.pursues_contact(entity) {
            self.set_temporary_destination(entity, None);
        }
    }

    pub(super) fn set_combat_paused(&mut self, entity: SlotHandle, paused: bool) {
        let Some(unit) = self.movement.units.get_mut(entity.slot) else {
            return;
        };
        unit.set_combat_paused(paused);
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
                threat_avoidance: None,
                surface: None,
                points: vec![anchor],
                kind: OrderKind::ForceHold,
                index: 0,
                forward_yield_used: false,
                near_yielded: Vec::new(),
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
        unit.clear_arc_and_straight();
        unit.projected_goal = None;
        unit.guard_retry_at = None;
        if let Some(request) = unit.request.take() {
            self.movement.requests.remove(&request);
        }
        if unit.reserved().is_some() {
            unit.path.truncate(1);
        } else {
            unit.path.clear();
        }
        unit.retries = 0;
        unit.replans = 0;
        self.movement.active.set(entity.slot as usize, true);
        if unit.path.is_empty() && !unit.combat_paused() {
            let request = (self.frame, entity);
            unit.request = Some(request);
            self.movement.requests.insert(request);
        }
    }
}
