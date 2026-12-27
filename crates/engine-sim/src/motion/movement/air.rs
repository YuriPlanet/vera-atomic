// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded order and route interfaces for persistent air movement.
use super::*;

impl Movement {
    pub(crate) fn approaching(&self, actor: SlotHandle, goal: CellCoord) -> bool {
        self.units
            .get(actor.slot)
            .and_then(|u| u.orders.front())
            .is_some_and(|o| o.points.get(o.index) == Some(&goal))
    }
}
impl Sim {
    pub(crate) fn air_approach_active(&self, actor: SlotHandle, _goal: CellCoord) -> bool {
        self.entities.vector_bodies.get(actor.slot).is_some()
    }
    fn air_waypoints(&self, entity: SlotHandle) -> Option<&crate::vector_body::WaypointGuidance> {
        self.entities.vector_bodies.get(entity.slot)?.waypoints()
    }
    fn takeoff_profile(&self, entity: SlotHandle) -> Option<engine_schema::LocomotorId> {
        if self.entities.vector_bodies.get(entity.slot).is_some()
            || !self.movement.has_anchor(entity)
        {
            return None;
        }
        let id = self
            .effective_locomotor_for_override(entity, self.status_locomotor(entity))
            .ok()??;
        let motion = self.rules.locomotors[id.0 as usize]
            .vector_motion
            .as_ref()?;
        let can_lift = motion.lands_when_idle() && self.can_take_off_with_load(entity);
        can_lift.then_some(id)
    }

    pub(crate) fn accepts_flight_order(&self, entity: SlotHandle) -> bool {
        if self
            .air_waypoints(entity)
            .is_some_and(|route| route.pass.is_some())
        {
            return false;
        }
        self.air_waypoints(entity).is_some()
            || self.takeoff_profile(entity).is_some()
            || (self.entities.vector_bodies.get(entity.slot).is_some()
                && !self
                    .entities
                    .statuses
                    .ground_override_ids(&self.rules, entity)
                    .is_empty())
    }

    /// Grounded flight controllers use the same destination policy as active flyers.
    pub fn uses_flight_orders(&self, entity: crate::EntityId) -> bool {
        self.registry
            .get(entity)
            .is_some_and(|e| self.accepts_flight_order(e))
    }

    pub(super) fn start_ordered_flight(&mut self, entity: SlotHandle) {
        if self.entities.vector_bodies.get(entity.slot).is_some() {
            let cancels = self
                .entities
                .statuses
                .ground_override_ids(&self.rules, entity);
            for id in cancels {
                self.set_status_presence(entity, id, false);
            }
            if self
                .entities
                .vector_bodies
                .get(entity.slot)
                .is_some_and(|body| body.waypoints().is_none())
            {
                let pose = self.stored_spatial_pose(entity.slot as usize);
                let body = self
                    .entities
                    .vector_bodies
                    .get_mut(entity.slot)
                    .expect("vector body checked");
                if let Some(contact) = self
                    .rules
                    .locomotors
                    .get(body.profile.0 as usize)
                    .and_then(|def| def.vector_motion.as_ref())
                    .map(|motion| motion.ground_contact.into())
                {
                    body.guidance = crate::vector_body::VectorGuidance::Waypoints(
                        crate::vector_body::WaypointGuidance::new(pose),
                    );
                    body.ground_contact = contact;
                }
            }
        }
        if let Some(profile) = self.takeoff_profile(entity) {
            self.take_off_controlled(entity, profile);
        }
    }

    pub(crate) fn record_air_boundary(&mut self, entity: SlotHandle) {
        self.movement.diagnostics.push(MovementDiagnostic {
            frame: self.frame,
            entity: self.registry.id(entity),
            kind: MovementDiagnosticKind::AirBoundary,
        });
    }
    pub(crate) fn record_air_profile_problem(&mut self, entity: SlotHandle) {
        self.movement.diagnostics.push(MovementDiagnostic {
            frame: self.frame,
            entity: self.registry.id(entity),
            kind: MovementDiagnosticKind::AirProfile,
        });
    }
    pub(crate) fn record_locomotor_conflict(&mut self, entity: SlotHandle) {
        self.movement.diagnostics.push(MovementDiagnostic {
            frame: self.frame,
            entity: self.registry.id(entity),
            kind: MovementDiagnosticKind::ConflictingLocomotorOverrides,
        });
    }
    pub(crate) fn preflight_air_movement(
        &self,
        entity: SlotHandle,
        target: CellCoord,
    ) -> Option<CellCoord> {
        (self.is_alive_slot(entity)
            && self.accepts_flight_order(entity)
            && self
                .map
                .as_ref()
                .is_some_and(|map| map.cell(target).is_some()))
        .then_some(target)
    }

    pub(crate) fn commit_prepared_air_movement(
        &mut self,
        entity: SlotHandle,
        target: CellCoord,
        source: Option<SlotHandle>,
    ) {
        self.start_ordered_flight(entity);
        self.clear_force_attack(entity);
        let position = self.entities.positions[entity.slot as usize];
        let flight = self
            .entities
            .vector_bodies
            .get_mut(entity.slot)
            .expect("preflighted air movement");
        flight.order_source = source;
        flight
            .waypoints_mut()
            .expect("preflighted guidance")
            .set_order(&[target], false, false, false, position);
        flight.halted = false;
        self.movement.work.orders_accepted += 1;
    }

    pub(super) fn split_player_movement(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
    ) -> Option<(Vec<SlotHandle>, Vec<SlotHandle>)> {
        let mut sorted = entities.to_vec();
        sorted.sort_unstable();
        if house.0 as usize >= self.houses.len()
            || sorted.is_empty()
            || sorted.windows(2).any(|pair| pair[0] == pair[1])
            || sorted.iter().any(|&entity| {
                !self.is_alive_slot(entity) || self.owner_slot(entity) != Some(house)
            })
        {
            self.reject_move();
            return None;
        }
        Some(
            sorted
                .into_iter()
                .partition(|entity| self.accepts_flight_order(*entity)),
        )
    }

    pub(crate) fn issue_combined_movement(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        points: &[CellCoord],
        append: bool,
        patrol: bool,
    ) {
        self.issue_combined_movement_with_threat(house, entities, points, (append, patrol, None));
    }

    pub(crate) fn issue_combined_movement_with_threat(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        points: &[CellCoord],
        (append, patrol, coefficient): (bool, bool, Option<std::num::NonZeroU32>),
    ) {
        let Some((air, ground)) = self.split_player_movement(house, entities) else {
            return;
        };
        if !ground.is_empty()
            && self.issue_movement_with_threat(
                house,
                &ground,
                points,
                (append, patrol, coefficient),
            )
        {
            self.finish_movement_order(&ground, patrol);
        }
        if !air.is_empty()
            && self.issue_air_movement(
                house,
                &air,
                points,
                append,
                if patrol {
                    OrderKind::Patrol
                } else {
                    OrderKind::Move
                },
            )
        {
            self.finish_movement_order(&air, patrol);
        }
    }

    pub(crate) fn finish_movement_order(&mut self, entities: &[SlotHandle], patrol: bool) {
        self.note_orders(entities);
        self.cancel_gather(entities);
        for &entity in entities {
            self.cancel_approach(entity);
        }
        if !patrol {
            for &entity in entities {
                self.interrupt_weapon_operations(entity);
            }
        }
    }

    pub(crate) fn issue_combined_stop(&mut self, house: HouseId, entities: &[SlotHandle]) {
        let Some((air, ground)) = self.split_player_movement(house, entities) else {
            return;
        };
        if !ground.is_empty() {
            self.issue_stop(house, &ground);
            self.note_orders(&ground);
            for &entity in &ground {
                self.cancel_approach(entity);
                self.interrupt_weapon_operations(entity);
            }
        }
        if !air.is_empty() && self.issue_air_stop(house, &air) {
            for &entity in &air {
                self.interrupt_weapon_operations(entity);
            }
        }
    }

    pub(super) fn air_movement_status(&self, entity: SlotHandle) -> Option<MovementStatus> {
        self.air_waypoints(entity).map(|flight| MovementStatus {
            ready: flight.head >= flight.len,
            arrivals: flight.arrivals,
            cycles: flight.cycles,
        })
    }

    pub(super) fn issue_air_movement(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        points: &[CellCoord],
        append: bool,
        kind: OrderKind,
    ) -> bool {
        let Some(map) = self.map.as_ref() else {
            self.reject_move();
            return false;
        };
        let mut sorted = entities.to_vec();
        sorted.sort_unstable();
        if house.0 as usize >= self.houses.len()
            || sorted.is_empty()
            || points.is_empty()
            || points.len() > MAX_WAYPOINTS
            || sorted.windows(2).any(|pair| pair[0] == pair[1])
            || points.iter().any(|&cell| map.cell(cell).is_none())
            || sorted.iter().any(|&entity| {
                !self.is_alive_slot(entity)
                    || self.owner_slot(entity) != Some(house)
                    || !self.accepts_flight_order(entity)
                    || self.air_waypoints(entity).is_some_and(|flight| {
                        append && flight.remaining() + points.len() > MAX_WAYPOINTS
                    })
            })
        {
            self.reject_move();
            return false;
        }
        for entity in sorted {
            self.start_ordered_flight(entity);
            if !append {
                self.clear_force_attack(entity);
            }
            let position = self.entities.positions[entity.slot as usize];
            let flight = self
                .entities
                .vector_bodies
                .get_mut(entity.slot)
                .expect("validated flight");
            let attack_move = kind == OrderKind::AttackMove
                && flight.service.is_none()
                && self
                    .weapons
                    .template_has_weapon(self.entities.templates[entity.slot as usize]);
            let route = flight.waypoints_mut().expect("validated guidance");
            route.set_order(points, append, kind == OrderKind::Patrol, false, position);
            if attack_move {
                route.legs[usize::from(route.len - 1)] = crate::vector_body::Leg::Engage;
            }
            flight.halted = false;
            flight.order_source = None;
        }
        self.movement.work.orders_accepted += 1;
        true
    }

    pub(crate) fn issue_air_stop(&mut self, house: HouseId, entities: &[SlotHandle]) -> bool {
        let mut sorted = entities.to_vec();
        sorted.sort_unstable();
        if house.0 as usize >= self.houses.len()
            || sorted.is_empty()
            || sorted.windows(2).any(|pair| pair[0] == pair[1])
            || sorted.iter().any(|&entity| {
                !self.is_alive_slot(entity)
                    || self.owner_slot(entity) != Some(house)
                    || !self.accepts_flight_order(entity)
            })
        {
            self.reject_move();
            return false;
        }
        self.note_orders(&sorted);
        self.cancel_gather(&sorted);
        for entity in sorted {
            self.clear_force_attack(entity);
            self.clear_flight_orders(entity);
        }
        self.movement.work.orders_accepted += 1;
        true
    }

    fn clear_flight_orders(&mut self, entity: SlotHandle) {
        if self.air_waypoints(entity).is_none() {
            return;
        }
        let body = self
            .entities
            .vector_bodies
            .get_mut(entity.slot)
            .expect("validated flight");
        body.order_source = None;
        let flight = body.waypoints_mut().expect("validated guidance");
        flight.clear_orders();
        flight.holding = self.entities.positions[entity.slot as usize].cell_floor();
    }

    /// Status transitions own no player input and must not count as admitted
    /// commands. Reuse the same cancellation and ground lease rules as Stop.
    pub(crate) fn clear_field_orders(&mut self, entity: SlotHandle) {
        self.cancel_gather(std::slice::from_ref(&entity));
        self.clear_force_attack(entity);
        self.cancel_combat_movement(entity);
        self.clear_flight_orders(entity);
        self.cancel_approach(entity);
        self.interrupt_weapon_operations(entity);
    }

    pub(crate) fn issue_route_move(&mut self, entity: SlotHandle, target: CellCoord) -> bool {
        if !self.is_alive_slot(entity)
            || self
                .map
                .as_ref()
                .is_none_or(|map| map.cell(target).is_none())
        {
            return false;
        }
        let position = self.entities.positions[entity.slot as usize];
        if let Some(flight) = self
            .entities
            .vector_bodies
            .get_mut(entity.slot)
            .filter(|body| body.waypoints().is_some())
        {
            let waypoints = flight.waypoints_mut().expect("validated guidance");
            if waypoints.route
                && waypoints.head < waypoints.len
                && waypoints.points[waypoints.head as usize] == target
            {
                return true;
            }
            waypoints.set_order(&[target], false, false, true, position);
            flight.order_source = None;
            flight.halted = false;
            return true;
        }
        if self.entities.vector_bodies.get(entity.slot).is_some() {
            return false;
        }
        if self
            .movement
            .units
            .get(entity.slot)
            .and_then(|unit| unit.orders.front())
            .is_some_and(|order| order.points.get(order.index) == Some(&target))
        {
            return true;
        }
        let mut budget = crate::search::FORMATION_LIMIT;
        let mut leases = crate::topology::lease::LeaseTransaction::new(self, &[entity]);
        let Ok(Some((destination, _lease))) =
            self.preflight_single_movement(entity, target, &mut leases, &mut budget)
        else {
            return false;
        };
        self.commit_prepared_movement(entity, destination);
        true
    }

    pub(crate) fn route_at_destination(
        &self,
        entity: SlotHandle,
        target: CellCoord,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let Some(pose) = self.spatial_pose_slot(entity) else {
            return Ok(false);
        };
        if pose.position.cell_floor() != target {
            return Ok(false);
        }
        if let Some(flight) = self
            .entities
            .vector_bodies
            .get(entity.slot)
            .filter(|body| body.waypoints().is_some())
        {
            if flight.blocked || flight.halted {
                return Ok(false);
            }
            let profile_id = match self.status_locomotor(entity) {
                Ok(Some(id)) => id,
                Ok(None) => flight.profile,
                Err(()) => return Ok(false),
            };
            let Some(profile) = self
                .rules
                .locomotors
                .get(profile_id.0 as usize)
                .filter(|locomotor| air_flight::valid_controlled_profile(locomotor))
                .and_then(|l| l.vector_motion.as_ref())
            else {
                return Ok(false);
            };
            let Some(ground) = self
                .support_height_below(pose, budget)?
                .or_else(|| self.terrain_z(pose.position))
            else {
                return Ok(false);
            };
            let expected = ground.to_bits().saturating_add(profile.preferred_height);
            return Ok((i128::from(pose.z.to_bits()) - i128::from(expected)).abs()
                <= i128::from(profile.lift_rate.max(1)));
        }
        Ok(self.entities.vector_bodies.get(entity.slot).is_none()
            && !self.movement.in_transit(entity))
    }
}
