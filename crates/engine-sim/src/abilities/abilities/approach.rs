// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Entity-input casts retain their original selection while travelling.
use super::*;
mod service;
impl Sim {
    pub fn context_cast(
        &self,
        house: HouseId,
        actor: EntityId,
        target: EntityId,
    ) -> Option<AbilityId> {
        let caster = self.ui_owned(house, actor).ok()?;
        if !self.is_spatial(caster) || self.is_attachment(caster) {
            return None;
        }
        let entity = self.registry.get(target)?;
        let mut budget = crate::search::FORMATION_LIMIT;
        if !self.visible_to_slot(house, entity, &mut budget).ok()?
            || self.topology_blueprint_pending(entity)
        {
            return None;
        }
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(caster),
            source: Some(caster),
            caster_house: Some(house),
            target: Some(entity),
            target_cell: Some(self.position_slot(entity)?.cell_floor()),
            target_surface: None,
            depth: 0,
            sequence_parent: None,
        };
        let template = self.template_slot(caster)?;
        for &ability in &self.rules.templates()[template.0 as usize].abilities {
            let def = &self.rules.abilities[ability.0 as usize];
            let Some(step) = def
                .cast_steps
                .first()
                .map(|id| &self.rules.cast_steps[id.0 as usize])
            else {
                continue;
            };
            if !step.context
                || (step.admission == engine_schema::StepAdmission::Service
                    && !self.has_service_slot(caster, entity))
                || !def
                    .activation
                    .triggers
                    .is_some_and(TriggerMode::allows_active)
            {
                continue;
            }
            let view = self.observe_mounted_ability(caster, ability);
            if view.busy
                || !view.upfront_affordable
                || view.cooldown_until.is_some_and(|d| d > self.frame)
            {
                continue;
            }
            if self.selection_matches_filters(
                caster.into(),
                entity,
                event,
                [def.target_filter, step.target_filter],
                step.require_visible_status,
                &mut budget,
            ) == Ok(true)
                && self.acquisition_conditions(caster.into(), ability, event, &mut budget)
                    == Ok(true)
                && self.ability_start_conditions_checked(
                    ability,
                    Event {
                        target: None,
                        target_cell: None,
                        ..event
                    },
                    &mut budget,
                ) == Ok(true)
            {
                return Some(ability);
            }
        }
        None
    }

    pub(crate) fn cast_entry_cell(&self, actor: SlotHandle) -> Option<CellCoord> {
        let casts = &self.operation_store.casts;
        casts.iter_caster(actor).find_map(|op| {
            let route = casts.get(op)?.approach?;
            route.entering.then_some(route.goal)
        })
    }
    pub(crate) fn cancel_approach(&mut self, actor: SlotHandle) {
        self.entities.retire_visit(actor);
        for h in self.operation_store.casts.for_caster(actor) {
            if let Some(session) = self.operation_store.casts.get_mut(h)
                && session.approach.take().is_some()
            {
                self.finish_session_cast(h, false, true);
            }
        }
    }

    pub(super) fn approach_cast(
        &mut self,
        session: &Session,
        selection: Selection,
        admission: engine_schema::StepAdmission,
    ) -> bool {
        let h = session.operation;
        let actor = session.caster.entity().expect("validated approach");
        let target = selection.entity.expect("validated entity input");
        let owner = self.entities.owners[target.slot as usize];
        if self.topology_blueprint_pending(target)
            || session.approach.is_some_and(|a| a.owner != owner)
        {
            self.finish_session_cast(h, false, true);
            return false;
        }
        // Moving to the target may itself start a recovery period. Leave the
        // step unprepared so both the target and its owner are checked again.
        if self.recovering(actor) {
            self.set_cast_ready(h, self.frame.saturating_add(1));
            return false;
        }
        if admission == engine_schema::StepAdmission::Service {
            return self.approach_service(actor, target, session);
        }
        let position = self.entities.positions[actor.slot as usize].cell_floor();
        let cells = self
            .template_cells(
                self.entities.templates[target.slot as usize],
                selection.cell,
            )
            .unwrap_or_default();
        let enter = admission == engine_schema::StepAdmission::Enter;
        let close = |c: CellCoord| c.x.abs_diff(position.x) <= 1 && c.y.abs_diff(position.y) <= 1;
        let air_approach = self.accepts_flight_order(actor);
        if enter
            && (air_approach
                || self.entities.surfaces[actor.slot as usize] != 0
                || self.entities.surfaces[target.slot as usize] != 0
                || actor == target)
        {
            self.finish_session_cast(h, false, true);
            return false;
        }
        if let Some(route) = session.approach.filter(|p| p.entering) {
            let goal = route.goal;
            if !cells.contains(&goal)
                || self.movement.occupant(goal) != Some(target)
                || !self.entry_route_valid(actor, target, goal)
            {
                self.finish_session_cast(h, false, true);
                return false;
            }
            if self.position_slot(actor) == Some(crate::movement::straight::center(goal)) {
                self.operation_store.casts.get_mut(h).unwrap().approach = None;
                self.cancel_combat_movement(actor);
                return true;
            }
            if !self.entry_in_progress(actor) {
                self.finish_session_cast(h, false, true);
                return false;
            }
            self.set_cast_ready(h, self.frame.saturating_add(1));
            return false;
        }
        let ready = cells.iter().copied().any(close)
            && !self.movement.in_transit(actor)
            && (!air_approach || self.grounded_pose(actor).is_some());
        if ready && enter {
            // Pick the closest actual footprint cell, including disjoint
            // footprints. Never take a diagonal through a closed corner.
            let entry = cells
                .iter()
                .copied()
                .filter(|&cell| close(cell) && self.entry_route_valid(actor, target, cell))
                .min_by_key(|cell| {
                    (
                        cell.x.abs_diff(position.x) + cell.y.abs_diff(position.y),
                        cell.x,
                        cell.y,
                    )
                });
            if let Some(goal) = entry {
                if self.cast_entry_cell(actor).is_some() {
                    self.finish_session_cast(h, false, true);
                    return false;
                }
                self.operation_store.casts.get_mut(h).unwrap().approach = Some(Approach {
                    goal,
                    owner,
                    entering: true,
                });
                self.stop_ground_travel(actor, true);
                self.set_cast_ready(h, self.frame.saturating_add(1));
                return false;
            }
        } else if ready {
            if session.approach.is_some() {
                self.cancel_combat_movement(actor);
                self.operation_store.casts.get_mut(h).unwrap().approach = None;
            }
            return true;
        }
        if let Some(Approach { goal, .. }) = session.approach {
            let active = if air_approach {
                self.air_approach_active(actor, goal)
            } else {
                self.movement.approaching(actor, goal)
            };
            if !active {
                self.finish_session_cast(h, false, true);
                return false;
            }
        } else {
            let mut candidates = Vec::new();
            for &cell in &cells {
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let (Some(x), Some(y)) = (cell.x.checked_add(dx), cell.y.checked_add(dy))
                        else {
                            continue;
                        };
                        if enter
                            && !self.entry_crossing_allowed(actor, target, CellCoord { x, y }, cell)
                        {
                            continue;
                        }
                        let distance = u64::from(position.x.abs_diff(x))
                            .saturating_pow(2)
                            .saturating_add(u64::from(position.y.abs_diff(y)).saturating_pow(2));
                        candidates.push((distance, x, y));
                    }
                }
            }
            candidates.sort_unstable();
            candidates.dedup();
            let goal = if air_approach {
                self.approach_destination_air(actor, &cells, candidates)
            } else {
                self.approach_destination(actor, position, candidates)
                    .unwrap_or_else(|()| {
                        self.abilities.reject(AbilityDiagnosticKind::CaptureBudget);
                        None
                    })
            };
            let Some(goal) = goal else {
                self.finish_session_cast(h, false, true);
                return false;
            };
            if air_approach {
                self.commit_prepared_air_movement(actor, goal, None);
            } else {
                self.commit_prepared_movement(actor, goal);
            }
            self.operation_store.casts.get_mut(h).unwrap().approach = Some(Approach {
                goal,
                owner,
                entering: false,
            });
        }
        self.set_cast_ready(h, self.frame.saturating_add(1));
        false
    }
}
