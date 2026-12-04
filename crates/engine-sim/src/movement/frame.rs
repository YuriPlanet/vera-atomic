// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Per-frame ground movement planning and commit.

use super::*;
use crate::search::{SEARCH_LIMIT, SearchFailure, SearchProfile};

impl Sim {
    pub(crate) fn advance_movement<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        self.update_combat_movement();
        let Some(map) = self.map.as_ref() else {
            return;
        };
        let mut previous = None;
        for _ in 0..PATHS_PER_FRAME {
            let Some(request) = self.movement.requests.pop_first() else {
                break;
            };
            self.movement.work.requests_out_of_order |= previous.is_some_and(|key| request < key);
            previous = Some(request);
            self.movement.work.requests += 1;
            let entity = request.1;
            let Some(locomotor) = self.effective_ground_locomotor(entity).ok().flatten() else {
                let unit = self.movement.units.get_mut(entity.slot).unwrap();
                unit.request = None;
                unit.surface_paused = true;
                self.movement.active.set(entity.slot as usize, false);
                continue;
            };
            let unit = self.movement.units.get_mut(entity.slot).unwrap();
            unit.request = None;
            let target = unit.chase_destination.unwrap_or_else(|| {
                unit.orders.front().unwrap().points[unit.orders.front().unwrap().index]
            });
            let start = self.movement.anchors[entity.slot as usize]
                .as_ref()
                .unwrap()
                .cell
                .unwrap();
            let occupancy = &self.movement.occupancy;
            let locomotor = &self.rules.locomotors[locomotor.0 as usize];
            if !map.cell(start).is_some_and(|cell| {
                cell.allows_surface(locomotor.surfaces.0)
                    && locomotor.speed_by_land[usize::from(cell.land_type)] > 0
            }) {
                unit.surface_paused = true;
                self.movement.active.set(entity.slot as usize, false);
                continue;
            }
            if locomotor.mode == Some(engine_schema::LocomotorMode::Teleport)
                && unit.reserved.is_none()
            {
                unit.path.clear();
                unit.path.push_back(target);
                unit.straight = false;
                continue;
            }
            if unit.reserved.is_none()
                && self.entities.positions[entity.slot as usize] != straight::center(start)
            {
                unit.path.clear();
                unit.path.push_back(start);
                unit.straight = true;
                continue;
            }
            let profile = SearchProfile {
                surfaces: locomotor.surfaces.0,
                speed_by_land: &locomotor.speed_by_land,
            };
            let mut remaining = SEARCH_LIMIT;
            let mut path = Err(SearchFailure::NoPath);
            let direct = unit.replans == 0
                && unit.reserved.is_none()
                && start != target
                && unit
                    .orders
                    .front()
                    .is_some_and(|order| order.kind == OrderKind::Move)
                && self.entities.positions[entity.slot as usize] == straight::center(start)
                && straight::trace(
                    straight::center(start),
                    straight::center(target),
                    &mut remaining,
                    |from, to| {
                        straight::open_cross(
                            map,
                            from,
                            to,
                            profile.surfaces,
                            profile.speed_by_land,
                            |cell| occupancy.owner(cell).is_some(),
                        )
                    },
                );
            if direct {
                unit.path.clear();
                unit.path.push_back(target);
                unit.straight = true;
                path = Ok(());
            } else {
                unit.straight = false;
            }
            if !direct && unit.replans > 0 {
                path = self.movement.search.find_path(
                    map,
                    (start, target),
                    &profile,
                    |cell| occupancy.owner(cell).is_some(),
                    &mut remaining,
                    &mut unit.path,
                );
            }
            if path == Err(SearchFailure::NoPath) {
                path = self.movement.search.find_path(
                    map,
                    (start, target),
                    &profile,
                    |_| false,
                    &mut remaining,
                    &mut unit.path,
                );
            }
            self.movement.work.search_pops += SEARCH_LIMIT - remaining;
            match path {
                Ok(()) => {}
                Err(error) => {
                    let persistent = unit.force_movement
                        || unit
                            .orders
                            .front()
                            .is_some_and(|order| order.kind == OrderKind::Guard);
                    if persistent {
                        unit.guard_retry_at =
                            Some(self.frame.saturating_add(u64::from(RETRY_LIMIT)));
                        if unit.chase_destination.is_some() {
                            unit.chase_attempt = unit.chase_attempt.wrapping_add(1);
                        }
                    } else {
                        unit.orders.pop_front();
                        unit.combat_target = None;
                        unit.combat_paused = false;
                        unit.chase_destination = None;
                        unit.chase_candidate_target = None;
                        unit.chase_attempt = 0;
                    }
                    unit.retries = 0;
                    unit.replans = 0;
                    if persistent || unit.orders.is_empty() {
                        self.movement.active.set(entity.slot as usize, false);
                    } else {
                        let request = (self.frame, entity);
                        unit.request = Some(request);
                        self.movement.requests.insert(request);
                    }
                    self.movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: self.registry.id(entity),
                        kind: match error {
                            SearchFailure::NoPath => MovementDiagnosticKind::NoPath,
                            SearchFailure::Budget => MovementDiagnosticKind::SearchBudget,
                        },
                    });
                    let armed = !self.rules.templates()
                        [self.entities.templates[entity.slot as usize].0 as usize]
                        .weapon_slots
                        .is_empty();
                    self.movement.combat.set(
                        entity.slot as usize,
                        unit.force_movement
                            || unit.orders.front().is_some_and(|order| {
                                order.kind == OrderKind::Guard
                                    || (armed && order.kind == OrderKind::AttackMove)
                            }),
                    );
                }
            }
        }
        self.plan_motion();
        let mut contact_budget = self.movement.contact_work_remaining;
        let mut deltas = std::mem::take(&mut self.movement.deltas);
        for &delta in &deltas {
            self.commit_motion(delta);
        }
        for MotionDelta { entity, action } in deltas.drain(..) {
            if let MotionAction::Contact { target, cell } = action {
                self.dispatch_contact::<TRACE>(
                    entity,
                    target,
                    cell,
                    &mut contact_budget,
                    frame_derived,
                    frame_fused,
                );
            }
            if let MotionAction::Blocked(Some(YieldRequest { from, to, next })) = action
                && self.movement.active.contains(entity.slot as usize)
                && self
                    .movement
                    .units
                    .get(entity.slot)
                    .is_some_and(|unit| unit.path.front() == Some(&to))
            {
                // Keep the requester's occupied cell and immediate route clear.
                let mut forbidden = [from, next.unwrap_or(from)];
                forbidden.sort_unstable();
                self.request_local_yield(entity, to, &forbidden);
            }
        }
        self.movement.deltas = deltas;
        self.movement.work.contact_checks = contact::CONTACT_WORK_PER_FRAME - contact_budget;
    }
}
