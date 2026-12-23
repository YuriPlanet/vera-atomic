// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Entity-input casts retain their original selection while travelling.
use super::*;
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
            if !step.approach_adjacent()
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
            if [def.target_filter, step.target_filter]
                .into_iter()
                .flatten()
                .all(|id| {
                    self.target_filter(
                        self.rules.filters.get(id.0 as usize),
                        event,
                        caster,
                        entity,
                        None,
                        &mut budget,
                    ) == Ok(true)
                })
                && def
                    .start_conditions
                    .iter()
                    .all(|&id| self.target_condition(event, id, &mut budget) == Ok(true))
            {
                return Some(ability);
            }
        }
        None
    }

    pub(crate) fn cancel_approach(&mut self, actor: SlotHandle) {
        for h in self.operation_store.casts.for_caster(actor) {
            if let Some(session) = self.operation_store.casts.get_mut(h)
                && session.approach.take().is_some()
            {
                self.finish_session_cast(h, false, true);
            }
        }
    }

    pub(super) fn approach_cast(&mut self, session: &Session, selection: Selection) -> bool {
        let h = session.operation;
        let actor = session.caster.entity().expect("validated approach");
        let target = selection.entity.expect("validated entity input");
        let owner = self.entities.owners[target.slot as usize];
        let position = self.entities.positions[actor.slot as usize].cell_floor();
        let cells = self
            .template_cells(
                self.entities.templates[target.slot as usize],
                selection.cell,
            )
            .unwrap_or_default();
        let adjacent = cells
            .iter()
            .any(|c| c.x.abs_diff(position.x) <= 1 && c.y.abs_diff(position.y) <= 1);
        if self.topology_blueprint_pending(target)
            || session.approach.is_some_and(|(_, o)| o != owner)
        {
            self.finish_session_cast(h, false, true);
            return false;
        }
        let air_approach = self.accepts_flight_order(actor);
        let ready = adjacent
            && !self.movement.in_transit(actor)
            && (!air_approach || self.grounded_pose(actor).is_some());
        if ready {
            if session.approach.is_some() {
                self.cancel_combat_movement(actor);
                self.operation_store.casts.get_mut(h).unwrap().approach = None;
            }
            return true;
        }
        if let Some((goal, _)) = session.approach {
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
                self.commit_prepared_air_movement(actor, goal);
            } else {
                self.commit_prepared_movement(actor, goal);
            }
            self.operation_store.casts.get_mut(h).unwrap().approach = Some((goal, owner));
        }
        self.set_cast_ready(h, self.frame.saturating_add(1));
        false
    }
}
