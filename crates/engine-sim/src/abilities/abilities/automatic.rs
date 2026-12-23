// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::weapons::ForceTarget;
use engine_schema::AutoSearchOrigin;

pub(super) enum AutoSelection {
    Selected(Selection),
    Missing,
    InvalidOrigin,
    Budget,
}

impl Sim {
    /// Resolve a stage before selecting its best candidate, so all authored
    /// filters participate in ranking even when MaxTargets is one.
    pub(super) fn automatic_cast_selection(
        &mut self,
        session: &Session,
        step: StepInfo,
    ) -> AutoSelection {
        let Some(input) = step.input else {
            return AutoSelection::Missing;
        };
        let record = *self.operation_store.record(session.operation);
        let bound = record.trigger.weapon().map(|weapon| weapon.target);
        let Some(area_id) = step.auto_search_area else {
            if self.fog.is_some()
                && let Some(ForceTarget::Entity(entity) | ForceTarget::HostileEntity(entity)) =
                    bound
            {
                let mut budget = self.area_work_remaining;
                let visible = self.visible_to_slot(record.initiator_house, entity, &mut budget);
                self.area_work_remaining = budget;
                match visible {
                    Ok(true) => {}
                    Ok(false) => return AutoSelection::Missing,
                    Err(()) => return AutoSelection::Budget,
                }
            }
            return match (input, bound) {
                (input, Some(ForceTarget::Entity(entity) | ForceTarget::HostileEntity(entity))) => {
                    self.selection_from_entity(input, entity)
                }
                (CastInput::Cell, Some(ForceTarget::Cell(cell))) => {
                    AutoSelection::Selected(Selection {
                        public: AbilityTarget::Cell(cell),
                        entity: None,
                        cell,
                        prepared: false,
                    })
                }
                (CastInput::Cell, Some(ForceTarget::Surface(target))) => {
                    AutoSelection::Selected(Selection {
                        public: AbilityTarget::Surface(target),
                        entity: None,
                        cell: target.node.cell,
                        prepared: false,
                    })
                }
                _ => AutoSelection::Missing,
            };
        };
        let Some(&area) = self.rules.search_areas.get(area_id.0 as usize) else {
            return AutoSelection::Missing;
        };
        let Some(caster) = session.caster.entity() else {
            return AutoSelection::Missing;
        };
        let pose = if step.auto_search_origin == Some(AutoSearchOrigin::Previous) {
            let Some(target) = session.previous_target else {
                return AutoSelection::Missing;
            };
            match self.sample_cast_origin(record.initiator_house, target) {
                Ok(pose) => pose,
                Err(AbilityDiagnosticKind::CaptureBudget) => return AutoSelection::Budget,
                Err(_) => return AutoSelection::InvalidOrigin,
            }
        } else {
            let Some(pose) = self.spatial_pose_slot(caster) else {
                return AutoSelection::Missing;
            };
            pose
        };
        let (target, target_cell, target_surface) = match bound {
            Some(ForceTarget::Entity(entity) | ForceTarget::HostileEntity(entity)) => {
                (Some(entity), None, None)
            }
            Some(ForceTarget::Cell(cell)) => (None, Some(cell), None),
            Some(ForceTarget::Surface(surface)) => (None, Some(surface.node.cell), Some(surface)),
            None => (None, None, None),
        };
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(caster),
            source: Some(caster),
            caster_house: Some(record.initiator_house),
            target,
            target_cell,
            target_surface,
            depth: 0,
            sequence_parent: None,
        };
        let ability_filter = self.rules.abilities[record.ability.0 as usize].target_filter;
        let mut best = None;
        let mut budget = self.area_work_remaining;
        let first_acquisition = match self.first_acquisition_input(session, &mut budget) {
            Ok(first) => first,
            Err(()) => {
                self.area_work_remaining = budget;
                return AutoSelection::Budget;
            }
        };
        let result = self.visit_area_matches_at(
            (caster, pose),
            event,
            area,
            (
                None,
                matches!(
                    area.shape,
                    engine_schema::AreaShape::Cone { .. } | engine_schema::AreaShape::Line { .. }
                ),
            ),
            &mut budget,
            |candidate, bound_event, _, remaining| {
                if first_acquisition
                    && !self.acquisition_conditions(
                        session.caster,
                        record.ability,
                        bound_event,
                        remaining,
                    )?
                {
                    return Ok(());
                }
                if self.fog.is_some()
                    && !self.visible_to_slot(record.initiator_house, candidate.entity, remaining)?
                {
                    return Ok(());
                }
                if !self.selection_matches_filters(
                    session.caster,
                    candidate.entity,
                    bound_event,
                    [ability_filter, step.target_filter],
                    remaining,
                )? {
                    return Ok(());
                }
                if best.is_none_or(|current| candidate < current) {
                    best = Some(candidate);
                }
                Ok(())
            },
        );
        self.area_work_remaining = budget;
        if result.is_err() {
            return AutoSelection::Budget;
        }
        let Some(candidate) = best else {
            return AutoSelection::Missing;
        };
        self.selection_from_entity(input, candidate.entity)
    }

    /// A point sampled from an entity freezes its cell and supporting surface.
    /// Entity inputs instead follow the live identity, subject to visibility.
    fn selection_from_entity(&self, input: CastInput, entity: SlotHandle) -> AutoSelection {
        let Some(pose) = self.spatial_pose_slot(entity) else {
            return AutoSelection::Missing;
        };
        let cell = pose.position.cell_floor();
        let public = match input {
            CastInput::Entity => {
                let Some(id) = self.registry.id(entity) else {
                    return AutoSelection::Missing;
                };
                AbilityTarget::Entity(id)
            }
            CastInput::Cell if pose.layer == Layer::Ground && pose.surface_id != 0 => {
                AbilityTarget::Surface(SurfaceTarget {
                    node: engine_map::SurfaceNode {
                        cell,
                        surface: engine_map::SurfaceId(pose.surface_id),
                    },
                    position: Position::at_cell_center(cell),
                })
            }
            CastInput::Cell => AbilityTarget::Cell(cell),
        };
        AutoSelection::Selected(Selection {
            public,
            entity: (input == CastInput::Entity).then_some(entity),
            cell,
            prepared: false,
        })
    }
}
