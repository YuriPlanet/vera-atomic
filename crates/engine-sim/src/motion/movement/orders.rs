// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Movement order admission and installation.

use super::*;

impl Sim {
    pub(crate) fn issue_surface_movement(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        target: engine_map::SurfaceNode,
        append: bool,
    ) -> bool {
        let Some(map) = self.map.clone() else {
            self.reject_move();
            return false;
        };
        if house.0 as usize >= self.houses.len()
            || entities.is_empty()
            || map.surface_cell(target).is_none()
        {
            self.reject_move();
            return false;
        }
        let mut actors = entities.to_vec();
        actors.sort_unstable();
        if actors.windows(2).any(|pair| pair[0] == pair[1])
            || actors.iter().any(|&entity| {
                !self.movement_actor_valid_on_surface(house, entity)
                    || (map.has_outside_playable_cells()
                        && !self.path_cell_playable(entity, target))
                    || (append
                        && self.movement.units.get(entity.slot).is_some_and(|unit| {
                            unit.orders
                                .iter()
                                .map(|order| order.points.len())
                                .sum::<usize>()
                                >= MAX_WAYPOINTS
                        }))
            })
        {
            self.reject_move();
            return false;
        }
        if actors.len() > 1 {
            if target.surface.0 == 0
                && actors
                    .iter()
                    .all(|entity| self.entities.surfaces[entity.slot as usize] == 0)
            {
                return self.issue_movement_kind(
                    house,
                    &actors,
                    &[target.cell],
                    append,
                    OrderKind::Move,
                );
            }
            return self.issue_layered_formation(
                &map,
                &actors,
                &[target.cell],
                append,
                OrderKind::Move,
                Some(target.surface),
            );
        }
        let entity = actors[0];
        self.install_movement_order_on_surface(
            entity,
            vec![target.cell],
            append,
            OrderKind::Move,
            Some(target.surface),
        );
        self.movement.work.orders_accepted += 1;
        true
    }
    /// Scatter checks four adjacent cells per actor in stable handle order.
    pub(crate) fn issue_scatter(&mut self, house: HouseId, entities: &[SlotHandle]) {
        if self.map.is_none() || house.0 as usize >= self.houses.len() || entities.is_empty() {
            self.reject_move();
            return;
        }
        let mut actors = entities.to_vec();
        actors.sort_unstable();
        if actors.windows(2).any(|pair| pair[0] == pair[1])
            || actors
                .iter()
                .any(|&entity| !self.movement_actor_valid(house, entity))
        {
            self.reject_move();
            return;
        }
        let map = self.map.as_ref().unwrap();
        let Some(bounds) = map.bounds() else { return };
        self.movement.picked.resize(bounds.len(), 0);
        if self.movement.pick_stamp == u32::MAX {
            self.movement.picked.fill(0);
            self.movement.pick_stamp = 0;
        }
        self.movement.pick_stamp += 1;
        let stamp = self.movement.pick_stamp;
        let mut destinations = Vec::with_capacity(actors.len());
        for (index, &actor) in actors.iter().enumerate() {
            let Some(id) = self.effective_ground_locomotor(actor).ok().flatten() else {
                continue;
            };
            let locomotor = &self.rules.locomotors[id.0 as usize];
            let origin = self
                .movement
                .units
                .get(actor.slot)
                .and_then(Unit::reserved_cell)
                .or_else(|| {
                    self.movement.anchors[actor.slot as usize]
                        .as_ref()
                        .and_then(Anchor::cell)
                })
                .expect("validated anchor");
            let directions = [(1_i32, 0_i32), (0, 1), (-1, 0), (0, -1)];
            for offset in 0..directions.len() {
                self.movement.work.candidate_checks += 1;
                let (dx, dy) = directions[(index + offset) % directions.len()];
                let (Some(x), Some(y)) = (origin.x.checked_add(dx), origin.y.checked_add(dy))
                else {
                    continue;
                };
                let cell = CellCoord { x, y };
                let Some(grid_index) = bounds.index(cell) else {
                    continue;
                };
                if crate::search::clearance_ok(map, cell, locomotor.nav_clearance)
                    && map.can_cross_surfaces(origin, cell, locomotor.surfaces.0)
                    && map.cell(cell).is_some_and(|terrain| {
                        locomotor
                            .speed_by_land
                            .get(terrain.land_type as usize)
                            .is_some_and(|speed| *speed > 0)
                    })
                    && (self.nonexclusive_entity(actor)
                        || self
                            .movement
                            .select_lease(cell, self.ground_access(actor), Some(actor), None)
                            .is_some())
                    && self.movement.picked[grid_index.as_usize()] != stamp
                {
                    self.movement.picked[grid_index.as_usize()] = stamp;
                    destinations.push((actor, cell));
                    break;
                }
            }
        }
        for (actor, destination) in destinations {
            self.install_movement_order(actor, vec![destination], false, OrderKind::Move);
            self.note_orders(&[actor]);
            self.cancel_gather(&[actor]);
        }
        self.movement.work.orders_accepted += 1;
    }

    pub(crate) fn issue_movement(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        points: &[CellCoord],
        append: bool,
        patrol: bool,
    ) -> bool {
        self.issue_movement_with_threat(house, entities, points, (append, patrol, None))
    }

    pub(crate) fn issue_movement_with_threat(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        points: &[CellCoord],
        (append, patrol, coefficient): (bool, bool, Option<std::num::NonZeroU32>),
    ) -> bool {
        self.issue_movement_kind_with_threat(
            house,
            entities,
            points,
            (
                append,
                if patrol {
                    OrderKind::Patrol
                } else {
                    OrderKind::Move
                },
                coefficient,
            ),
        )
    }

    pub(super) fn movement_actor_valid(&self, house: HouseId, entity: SlotHandle) -> bool {
        !self.in_transit(entity)
            && self.movement_actor_valid_on_surface(house, entity)
            && self.entities.surfaces[entity.slot as usize] == 0
    }

    pub(super) fn movement_actor_valid_on_surface(
        &self,
        house: HouseId,
        entity: SlotHandle,
    ) -> bool {
        if !self.is_alive_slot(entity)
            || self
                .entities
                .vector_bodies
                .get(entity.slot)
                .is_some_and(|body| body.phase == crate::vector_body::MotionPhase::Body)
            || self.entities.owners[entity.slot as usize] != house
            || !(self.in_transit(entity) || self.can_move_topology(entity))
            || self
                .movement
                .anchors
                .get(entity.slot as usize)
                .and_then(Option::as_ref)
                .and_then(Anchor::cell)
                .is_none()
        {
            return false;
        }
        self.effective_ground_locomotor(entity)
            .ok()
            .flatten()
            .is_some_and(|id| is_ground_mode(self.rules.locomotors[id.0 as usize].mode))
    }

    pub(crate) fn commit_prepared_movement(&mut self, entity: SlotHandle, destination: CellCoord) {
        let surface = engine_map::SurfaceId(self.entities.surfaces[entity.slot as usize]);
        self.commit_movement_on(entity, destination, (surface.0 != 0).then_some(surface));
    }

    pub(crate) fn commit_movement_on(
        &mut self,
        entity: SlotHandle,
        destination: CellCoord,
        surface: Option<engine_map::SurfaceId>,
    ) {
        self.install_movement_order_on_surface(
            entity,
            vec![destination],
            false,
            OrderKind::Move,
            surface,
        );
        self.movement.work.orders_accepted += 1;
    }

    pub(super) fn install_movement_order(
        &mut self,
        entity: SlotHandle,
        points: Vec<CellCoord>,
        append: bool,
        kind: OrderKind,
    ) {
        self.install_movement_order_on_surface(entity, points, append, kind, None);
    }

    pub(super) fn install_movement_order_on_surface(
        &mut self,
        entity: SlotHandle,
        points: Vec<CellCoord>,
        append: bool,
        kind: OrderKind,
        surface: Option<engine_map::SurfaceId>,
    ) {
        self.install_movement_order_with_options(entity, points, append, kind, (surface, None));
    }

    pub(super) fn install_movement_order_with_options(
        &mut self,
        entity: SlotHandle,
        points: Vec<CellCoord>,
        append: bool,
        kind: OrderKind,
        (surface, coefficient): (Option<engine_map::SurfaceId>, Option<std::num::NonZeroU32>),
    ) {
        if !append {
            self.clear_force_attack(entity);
            self.movement.forget_contact(entity);
        }
        self.movement.cancel_pending_yield(entity);
        if self.movement.units.get(entity.slot).is_none() {
            self.movement.units.insert(entity.slot, Unit::default());
        }
        let actual = self.entities.positions[entity.slot as usize].cell_floor();
        let cut = if !append
            && self
                .movement
                .units
                .get(entity.slot)
                .is_some_and(|u| u.arc().is_some() && u.reserved().is_none())
        {
            self.effective_ground_locomotor(entity)
                .ok()
                .flatten()
                .and_then(|id| match self.rules.locomotors[id.0 as usize].corner_arc {
                    engine_schema::CornerArc::Cut(t) => Some(t as u64),
                    _ => None,
                })
        } else {
            None
        };
        let unit = self.movement.units.get_mut(entity.slot).unwrap();
        if !append || unit.orders.is_empty() {
            unit.order_revision = unit.order_revision.wrapping_add(1);
        }
        if !append {
            unit.guide = None;
            if let (Some(t), Some(mut arc)) = (cut, unit.arc()) {
                arc.cut = Some(t);
                unit.set_arc((arc.t < t).then_some(arc));
            }
            let finish_arc = matches!(kind, OrderKind::Move | OrderKind::AttackMove)
                && points.first().is_some_and(|&target| target != actual)
                && unit.arc().is_some();
            if !finish_arc {
                unit.clear_arc_and_straight();
            } else {
                unit.set_straight(false);
            }
            unit.projected_goal = None;
            if let Some(request) = unit.request.take() {
                self.movement.requests.remove(&request);
            }
            if unit.reserved().is_some() || finish_arc {
                unit.path.truncate(1);
            } else {
                unit.path.clear();
            }
            unit.orders.clear();
            unit.combat_target = None;
            unit.chase_destination = None;
            unit.chase_candidate_target = None;
            unit.chase_attempt = 0;
            unit.set_combat_paused(false);
            unit.force_movement = false;
            unit.guard_retry_at = None;
            unit.retries = 0;
            unit.replans = 0;
        }
        if append
            && unit.force_movement
            && unit
                .orders
                .front()
                .is_some_and(|order| order.kind == OrderKind::ForceHold)
        {
            unit.orders.pop_front();
            unit.projected_goal = None;
        }
        unit.orders.push_back(Order {
            threat_avoidance: coefficient,
            surface,
            points,
            kind,
            index: 0,
            forward_yield_used: false,
            near_yielded: Vec::new(),
        });
        // A timed link already owns its exit anchor. Use the ordinary hashed
        // queue while hidden, but never plan, engage or move before arrival.
        if !self.in_transit(entity) {
            self.activate_ground_orders(entity);
        }
    }

    pub(super) fn activate_ground_orders(&mut self, entity: SlotHandle) {
        let Some(unit) = self.movement.units.get_mut(entity.slot) else {
            return;
        };
        if unit.orders.is_empty() {
            return;
        }
        let armed = self
            .weapons
            .template_has_weapon(self.entities.templates[entity.slot as usize]);
        self.movement.combat.set(
            entity.slot as usize,
            unit.force_movement
                || unit.orders.front().is_some_and(|order| {
                    order.kind == OrderKind::Guard || (armed && order.kind == OrderKind::AttackMove)
                }),
        );
        self.movement.active.set(entity.slot as usize, true);
        if unit.path.is_empty() && unit.request.is_none() {
            let request = (self.frame, entity);
            unit.request = Some(request);
            self.movement.requests.insert(request);
        }
    }
    /// Read-only active order override for threat snapshot and path workers.
    #[allow(dead_code, reason = "Consumed by threat snapshot and path integration")]
    pub(crate) fn movement_threat_avoidance(&self, entity: SlotHandle) -> u32 {
        self.movement
            .units
            .get(entity.slot)
            .and_then(|unit| unit.orders.front())
            .and_then(|order| order.threat_avoidance)
            .map_or_else(
                || {
                    self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize]
                        .threat_avoidance_coefficient
                },
                std::num::NonZeroU32::get,
            )
    }

    pub(super) fn reject_move(&mut self) {
        self.movement.diagnostics.push(MovementDiagnostic {
            frame: self.frame,
            entity: None,
            kind: MovementDiagnosticKind::Rejected,
        });
    }
}

#[cfg(test)]
#[path = "threat_order_tests.rs"]
mod threat_order_tests;
