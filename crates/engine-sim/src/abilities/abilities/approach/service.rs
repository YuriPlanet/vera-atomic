// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A service visit is an entity-target cast whose final input claims a walkable
//! bay. It never replaces occupancy, teleports the guest or owns any resource.
use super::*;
use crate::motion::service::{ServicePhase, SurfaceVisit, Visit};
use engine_map::SurfaceId;

fn offset(center: CellCoord, delta: (i32, i32)) -> Option<CellCoord> {
    Some(CellCoord {
        x: center.x.checked_add(delta.0)?,
        y: center.y.checked_add(delta.1)?,
    })
}

fn candidate(from: CellCoord, cell: CellCoord) -> (u64, i32, i32) {
    (
        u64::from(from.x.abs_diff(cell.x))
            .saturating_pow(2)
            .saturating_add(u64::from(from.y.abs_diff(cell.y)).saturating_pow(2)),
        cell.x,
        cell.y,
    )
}

impl Sim {
    fn site_slots(
        &self,
        actor: SlotHandle,
        host: SlotHandle,
    ) -> Option<impl Iterator<Item = (u16, CellCoord)> + '_> {
        if self.entities.surface_visits.get(actor.slot).is_some()
            || self
                .entities
                .vector_bodies
                .get(actor.slot)
                .is_some_and(|body| body.service.is_some())
            || self.grounded_pose(actor).is_none()
            || self.grounded_pose(host)?.surface_id != 0
            || self.nonexclusive_entity(actor)
            || self.ground_access(actor).slots != engine_schema::SubCellSlots::One
            || !self.can_move_topology(actor)
            || self
                .effective_ground_locomotor(actor)
                .ok()
                .flatten()
                .is_none()
        {
            return None;
        }
        let def = &self.rules.templates()[self.template_slot(host)?.0 as usize];
        let site = def.surface_service.as_ref()?;
        let guest = &self.rules.templates()[self.template_slot(actor)?.0 as usize];
        if !self.rules.rules()[site.pulse.0 as usize].global && !guest.events.contains(&site.pulse)
        {
            return None;
        }
        let center = self.position_slot(host)?.cell_floor();
        let taken = self.entities.occupied_slots(host, None);
        Some(
            site.slots
                .iter()
                .enumerate()
                .filter_map(move |(i, &delta)| {
                    let cell = offset(center, delta)?;
                    (!taken[i]
                        && self.movement.passage_owner(cell) == Some(host)
                        && self
                            .movement
                            .cell_available_to(self.map.as_deref(), cell, actor))
                    .then_some((i as u16, cell))
                }),
        )
    }

    pub(super) fn has_service_slot(&self, actor: SlotHandle, host: SlotHandle) -> bool {
        self.site_slots(actor, host)
            .is_some_and(|mut slots| slots.next().is_some())
    }

    fn reachable_service_cell(
        &mut self,
        actor: SlotHandle,
        mut cells: Vec<(u64, i32, i32)>,
    ) -> Option<CellCoord> {
        cells.sort_unstable();
        cells.dedup();
        let start = self.position_slot(actor)?.cell_floor();
        self.approach_on_surface(actor, start, SurfaceId(0), cells)
            .unwrap_or_else(|()| {
                self.abilities.reject(AbilityDiagnosticKind::CaptureBudget);
                None
            })
    }

    fn reserve_visit(
        &mut self,
        actor: SlotHandle,
        host: SlotHandle,
        op: OperationHandle,
    ) -> Option<CellCoord> {
        let origin = self.position_slot(actor)?.cell_floor();
        let slots: Vec<_> = self.site_slots(actor, host)?.collect();
        let options = slots
            .iter()
            .map(|&(_, cell)| candidate(origin, cell))
            .collect();
        let goal = self.reachable_service_cell(actor, options)?;
        let (index, _) = slots.into_iter().find(|&(_, cell)| cell == goal)?;
        let ability = self.operation_store.record(op).ability;
        self.entities.surface_visits.insert(
            actor.slot,
            SurfaceVisit {
                host,
                index,
                phase: ServicePhase::Returning,
                due: 0,
                assignment: Visit {
                    pending: Some(op),
                    ability,
                },
            },
        );
        self.entities.link_service(actor, host);
        Some(goal)
    }

    fn at_bay(&self, actor: SlotHandle, host: SlotHandle, goal: CellCoord) -> bool {
        self.movement.passage_owner(goal) == Some(host)
            && self.movement.occupant(goal) == Some(actor)
            && !self.movement.in_transit(actor)
            && self
                .grounded_pose(actor)
                .is_some_and(|p| p.surface_id == 0 && p.position == Position::at_cell_center(goal))
    }

    pub(super) fn approach_service(
        &mut self,
        actor: SlotHandle,
        host: SlotHandle,
        session: &Session,
    ) -> bool {
        let op = session.operation;
        let goal = if let Some(route) = session.approach {
            if !self
                .entities
                .surface_visits
                .get(actor.slot)
                .is_some_and(|visit| visit.host == host && visit.assignment.pending == Some(op))
                || self.movement.passage_owner(route.goal) != Some(host)
            {
                self.finish_session_cast(op, false, true);
                return false;
            }
            route.goal
        } else if let Some(goal) = self.reserve_visit(actor, host, op) {
            goal
        } else {
            self.finish_session_cast(op, false, true);
            return false;
        };
        if self.at_bay(actor, host, goal) {
            self.operation_store.casts.get_mut(op).unwrap().approach = None;
            self.cancel_combat_movement(actor);
            return true;
        }
        if session.approach.is_none() {
            self.commit_movement_on(actor, goal, Some(SurfaceId(0)));
            self.operation_store.casts.get_mut(op).unwrap().approach = Some(Approach {
                goal,
                owner: self.entities.owners[host.slot as usize],
                entering: false,
            });
        } else if !self.movement.approaching(actor, goal) {
            self.finish_session_cast(op, false, true);
            return false;
        }
        self.set_cast_ready(op, self.frame.saturating_add(1));
        false
    }

    /// Commit the reservation only after the original cast itself succeeded.
    /// A failure, cancelled prepayment or stale target never starts a pulse.
    pub(in super::super) fn settle_visit(
        &mut self,
        actor: SlotHandle,
        operation: OperationHandle,
        commit: bool,
    ) {
        if let Some(visit) = self.entities.surface_visits.get_mut(actor.slot)
            && visit.assignment.pending == Some(operation)
        {
            if commit {
                visit.phase = ServicePhase::Parked;
                visit.assignment.pending = None;
                let template = self.entities.templates[visit.host.slot as usize];
                let site = self.rules.templates()[template.0 as usize]
                    .surface_service
                    .as_ref()
                    .unwrap();
                visit.due = self.frame.saturating_add(u64::from(site.start_delay));
            } else {
                self.entities.retire_visit(actor);
            }
        }
    }

    // Outbound routes use the exterior perimeter of this foundation. Retain
    // the bay while blocked. Once departure starts the ordinary movement order
    // and its real leases are authoritative, including after an interruption.
    fn exit_service(&mut self, actor: SlotHandle, host: SlotHandle) {
        let origin = self.entities.positions[actor.slot as usize].cell_floor();
        let center = self.entities.positions[host.slot as usize].cell_floor();
        let def = &self.rules.templates()[self.entities.templates[host.slot as usize].0 as usize];
        let mut options = Vec::new();
        for &delta in &def.footprint_passable {
            let Some(cell) = offset(center, delta) else {
                continue;
            };
            for dir in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                if let Some(next) = offset(cell, dir)
                    && self.movement.passage_owner(next).is_none()
                    && self.movement.occupant(next) != Some(host)
                {
                    options.push(candidate(origin, next));
                }
            }
        }
        if let Some(goal) = self.reachable_service_cell(actor, options) {
            self.commit_movement_on(actor, goal, Some(SurfaceId(0)));
            self.entities.retire_visit(actor);
        }
    }

    pub(crate) fn advance_surface_visit<const TRACE: bool>(
        &mut self,
        actor: SlotHandle,
        visit: SurfaceVisit,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        if visit.assignment.pending.is_some() || self.frame < visit.due {
            return;
        }
        let host = visit.host;
        let Some(site) = self.template_slot(host).and_then(|t| {
            self.rules.templates()[t.0 as usize]
                .surface_service
                .as_ref()
        }) else {
            self.entities.retire_visit(actor);
            return;
        };
        let center = self.entities.positions[host.slot as usize].cell_floor();
        let cell = site
            .slots
            .get(usize::from(visit.index))
            .and_then(|&d| offset(center, d));
        if !cell.is_some_and(|cell| self.at_bay(actor, host, cell)) {
            self.entities.retire_visit(actor);
            return;
        }
        let pulse = site.pulse;
        let complete = site.complete;
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(actor),
            target: Some(actor),
            source: Some(host),
            target_cell: None,
            target_surface: None,
            caster_house: self.owner_slot(actor),
            depth: 0,
            sequence_parent: None,
        };
        let mut budget = self.area_work_remaining;
        let check = (|| {
            if visit.phase == ServicePhase::Departing
                || crate::conditions::evaluate_bounded(self, event, site.complete, &mut budget)?
            {
                return Ok::<_, ()>(Some(ServicePhase::Departing));
            }
            // Repeat the accepted input's own authorization against current
            // ownership, alliances and tags. A stale order cannot be billed.
            let ability = &self.rules.abilities[visit.assignment.ability.0 as usize];
            let step = &self.rules.cast_steps[ability.cast_steps.last().unwrap().0 as usize];
            Ok(self
                .selection_matches_filters(
                    actor.into(),
                    host,
                    Event {
                        source: Some(actor),
                        target: Some(host),
                        target_cell: Some(center),
                        ..event
                    },
                    [ability.target_filter, step.target_filter],
                    step.require_visible_status,
                    &mut budget,
                )?
                .then_some(ServicePhase::Parked))
        })();
        self.area_work_remaining = budget;
        let phase = match check {
            Ok(Some(phase)) => phase,
            Ok(None) => {
                self.entities.retire_visit(actor);
                return;
            }
            Err(()) => {
                self.abilities.reject(AbilityDiagnosticKind::CaptureBudget);
                return;
            }
        };
        let current = self.entities.surface_visits.get_mut(actor.slot).unwrap();
        current.phase = phase;
        current.due = self.frame.saturating_add(site.period);
        if phase == ServicePhase::Departing {
            self.exit_service(actor, host);
        } else if !*fused {
            self.dispatch_tile_signal::<TRACE>(
                actor,
                Some(host),
                event.caster_house,
                pulse,
                derived,
                fused,
            );
            // A pulse may kill, move or transfer either participant. Never
            // inspect a replacement entity as if it were the original guest.
            if !self.is_alive_slot(actor)
                || !self.is_alive_slot(host)
                || !self
                    .entities
                    .surface_visits
                    .get(actor.slot)
                    .is_some_and(|v| v.host == host)
                || !cell.is_some_and(|seat| self.at_bay(actor, host, seat))
            {
                return;
            }
            let mut budget = self.area_work_remaining;
            let done = crate::conditions::evaluate_bounded(self, event, complete, &mut budget);
            self.area_work_remaining = budget;
            match done {
                Ok(true) => {
                    self.entities
                        .surface_visits
                        .get_mut(actor.slot)
                        .unwrap()
                        .phase = ServicePhase::Departing;
                    self.exit_service(actor, host);
                }
                Err(()) => self.abilities.reject(AbilityDiagnosticKind::CaptureBudget),
                Ok(false) => {}
            }
        }
    }
}
