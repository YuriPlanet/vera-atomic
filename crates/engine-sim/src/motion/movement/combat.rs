// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse, bounded movement reactions to weapon-system observations.
mod forced;
#[cfg(test)]
mod tests;

mod updates;

use super::*;
const COMBAT_WORK_PER_FRAME: usize = 65_536;
const COMBAT_WORK_PER_ENTITY: usize = 2_048;

impl Sim {
    /// A guard holding its post can take a passive action. Movement, a live
    /// attack order or a target being pursued take precedence.
    pub(crate) fn idle_at_post(&self, entity: SlotHandle) -> bool {
        self.navigation_idle(entity)
            && self.force_attack_target(entity).is_none()
            && self.live_combat_target(entity).is_none()
    }

    /// The movement queue of a posted guard stays non-empty. Only the
    /// current owner may check that it is holding, without an active target.
    pub fn holding_guard_post(&self, house: HouseId, id: crate::EntityId) -> bool {
        self.registry.get(id).is_some_and(|entity| {
            self.owner_slot(entity) == Some(house)
                && self
                    .movement
                    .units
                    .get(entity.slot)
                    .and_then(|v| v.orders.front())
                    .is_some_and(|order| order.kind.is_guard())
                && self.idle_at_post(entity)
        })
    }

    pub(crate) fn live_combat_target(&self, entity: SlotHandle) -> Option<SlotHandle> {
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
            || self.rules.templates()[self.entities.templates[victim.slot as usize].0 as usize]
                .acquire
                == engine_schema::Acquisition::CombatOrder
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
        if !guard && unit.is_some_and(|unit| !unit.orders.is_empty() || unit.reserved().is_some()) {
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
        self.issue_attack_move_with_threat(house, entities, target, append, None);
    }

    pub(crate) fn issue_attack_move_with_threat(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        target: CellCoord,
        append: bool,
        coefficient: Option<std::num::NonZeroU32>,
    ) {
        let Some((air, ground)) = self.split_player_movement(house, entities) else {
            return;
        };
        if !ground.is_empty()
            && self.issue_movement_kind_with_threat(
                house,
                &ground,
                &[target],
                (append, OrderKind::AttackMove, coefficient),
            )
        {
            self.note_orders(&ground);
            self.cancel_gather(&ground);
        }
        if !air.is_empty()
            && self.issue_air_movement(house, &air, &[target], append, OrderKind::AttackMove)
        {
            self.finish_movement_order(&air, false);
        }
    }

    /// A local guard post requires a valid ground anchor. An aircraft on
    /// a sortie or a passenger has no such post.
    pub fn can_guard_post(&self, house: HouseId, id: crate::EntityId) -> bool {
        self.registry
            .get(id)
            .is_some_and(|h| self.movement_actor_valid(house, h))
    }

    pub(crate) fn issue_guard(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        target: Option<CellCoord>,
        retaliate: bool,
    ) {
        let kind = if retaliate {
            OrderKind::Guard
        } else {
            OrderKind::Sentry
        };
        if let Some(target) = target {
            if self.issue_movement_kind(house, entities, &[target], false, kind) {
                self.note_orders(entities);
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
        self.note_orders(&sorted);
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
            self.install_movement_order(entity, vec![post], false, kind);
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
        self.stop_ground_travel(entity, false);
    }

    /// Entry and return both keep the last legal ground lease until commit.
    pub(crate) fn stop_ground_travel(&mut self, entity: SlotHandle, enter: bool) {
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
        let recenter = anchor.filter(|&cell| {
            unit.reserved().is_none()
                && (enter
                    || position.cell_floor() != cell
                    || unit.chase_destination.is_some()
                        && (unit.straight() || unit.path.front().copied() == anchor)
                        && position != straight::center(cell))
        });
        if let Some(request) = unit.request.take() {
            self.movement.requests.remove(&request);
        }
        unit.guide = None;
        unit.orders.clear();
        unit.clear_arc_and_straight();
        unit.speed_fraction = 0;
        unit.projected_goal = None;
        unit.combat_target = None;
        unit.set_combat_paused(false);
        unit.force_movement = false;
        unit.guard_retry_at = None;
        unit.chase_destination = None;
        unit.chase_candidate_target = None;
        unit.chase_attempt = 0;
        unit.retries = 0;
        unit.replans = 0;
        if let Some(cell) = unit.reserved_cell().or(recenter) {
            if unit.reserved().is_some() {
                unit.path.truncate(1);
            } else {
                unit.path.set_single_node(
                    self.movement.anchors[entity.slot as usize]
                        .as_ref()
                        .and_then(|anchor| anchor.placement)
                        .expect("ground lease")
                        .node(),
                );
                unit.set_straight(true);
            }
            unit.orders.push_back(Order {
                threat_avoidance: None,
                surface: None,
                points: vec![cell],
                kind: OrderKind::Stopping,
                index: 0,
                forward_yield_used: false,
                near_yielded: Vec::new(),
            });
            self.movement.active.set(entity.slot as usize, true);
        } else {
            unit.path.clear();
            self.movement.active.set(entity.slot as usize, false);
        }
    }

    /// Weapon observations are recorded after movement and take effect next frame.
    pub(crate) fn combat_move_enabled(&self, entity: SlotHandle) -> bool {
        if !self.is_alive_slot(entity) {
            return false;
        }
        if let Some(body) = self.entities.vector_bodies.get(entity.slot) {
            return body.waypoints().is_some_and(|route| route.engaging())
                && self.force_attack_target(entity).is_none();
        }
        self.movement.combat.contains(entity.slot as usize)
            && self
                .movement
                .units
                .get(entity.slot)
                .is_some_and(|unit| !unit.force_movement)
    }

    /// Register bounded pursuit only for a live movable shooter.
    pub(crate) fn force_movement_start(&mut self, entity: SlotHandle) {
        self.start_ordered_flight(entity);
        if !self.is_alive_slot(entity)
            || self.entities.surfaces[entity.slot as usize] != 0
            || !self.can_move_topology(entity)
        {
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
                threat_avoidance: None,
                surface: None,
                points: vec![anchor],
                kind: OrderKind::ForceHold,
                index: 0,
                forward_yield_used: false,
                near_yielded: Vec::new(),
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
        let armed = self
            .weapons
            .template_has_weapon(self.entities.templates[entity.slot as usize]);
        self.movement.combat.set(
            entity.slot as usize,
            unit.orders.front().is_some_and(|order| {
                order.kind.is_guard() || (armed && order.kind == OrderKind::AttackMove)
            }),
        );
    }

    pub(crate) fn pursues_contact(&self, entity: SlotHandle) -> bool {
        self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize]
            .pursue_contact
    }

    /// A failed weapon budget must not call this method. Guard keeps its last
    /// target outside weapon range until the bounded pursuit check rejects it.
    pub(crate) fn combat_move_observe(&mut self, entity: SlotHandle, target: Option<SlotHandle>) {
        if !self.combat_move_enabled(entity) {
            return;
        }
        let pursue = self.pursues_contact(entity);
        if let Some(route) = self
            .entities
            .vector_bodies
            .get_mut(entity.slot)
            .and_then(|body| body.waypoints_mut())
        {
            if target.is_some() || !pursue {
                route.contact = target;
            }
            return;
        }
        let Some(unit) = self.movement.units.get_mut(entity.slot) else {
            return;
        };
        if target.is_some()
            || (!pursue
                && unit
                    .orders
                    .front()
                    .is_none_or(|order| !order.kind.is_guard()))
        {
            unit.combat_target = target;
        } else if unit.combat_target.is_none() {
            self.resume_idle_guard(entity);
        }
    }

    /// Armed guards come here only after a complete, empty target scan. Never
    /// overwrite a queued player order or interrupt the return to the post.
    fn resume_idle_guard(&mut self, entity: SlotHandle) -> bool {
        let template = self.entities.templates[entity.slot as usize];
        if !self.rules.templates()[template.0 as usize]
            .route_cycle
            .as_ref()
            .is_some_and(|r| r.starts.on_idle_guard)
            || !self
                .movement
                .units
                .get(entity.slot)
                .is_some_and(|u| u.orders.len() == 1)
            || !self.navigation_idle(entity)
        {
            return false;
        }
        self.cancel_combat_movement(entity);
        self.begin_configured_route(entity, template);
        true
    }
}
