// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::weapons::ForceTarget;
use engine_schema::AutoSearchOrigin;

pub(super) enum AutoSelection {
    Selected(Selection),
    Missing,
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
                (
                    CastInput::Entity,
                    Some(ForceTarget::Entity(entity) | ForceTarget::HostileEntity(entity)),
                ) => {
                    let Some(id) = self.registry.id(entity) else {
                        return AutoSelection::Missing;
                    };
                    let Some(position) = self.position_slot(entity) else {
                        return AutoSelection::Missing;
                    };
                    AutoSelection::Selected(Selection {
                        public: AbilityTarget::Entity(id),
                        entity: Some(entity),
                        cell: position.cell_floor(),
                        prepared: false,
                    })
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
                (
                    CastInput::Cell,
                    Some(ForceTarget::Entity(entity) | ForceTarget::HostileEntity(entity)),
                ) => {
                    let Some(position) = self.position_slot(entity) else {
                        return AutoSelection::Missing;
                    };
                    let cell = position.cell_floor();
                    AutoSelection::Selected(Selection {
                        public: AbilityTarget::Cell(cell),
                        entity: None,
                        cell,
                        prepared: false,
                    })
                }
                _ => AutoSelection::Missing,
            };
        };
        let Some(&area) = self.rules.search_areas.get(area_id.0 as usize) else {
            return AutoSelection::Missing;
        };
        let Some(mut pose) = self.spatial_pose_slot(session.caster) else {
            return AutoSelection::Missing;
        };
        if step.auto_search_origin == Some(AutoSearchOrigin::Previous) {
            let Some(cell) = session.previous_cell else {
                return AutoSelection::Missing;
            };
            let position = Position::at_cell_center(cell);
            pose = SpatialPose {
                position,
                z: self.terrain_z(position).unwrap_or(SimFixed::from_bits(0)),
                layer: Layer::Ground,
                surface_id: 0,
            };
        }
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
            subject: SlotTarget::Entity(session.caster),
            source: Some(session.caster),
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
            (session.caster, pose),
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
                    && !self.acquisition_conditions(session, bound_event, remaining)?
                {
                    return Ok(());
                }
                if self.fog.is_some()
                    && !self.visible_to_slot(record.initiator_house, candidate.entity, remaining)?
                {
                    return Ok(());
                }
                for filter in [ability_filter, step.target_filter].into_iter().flatten() {
                    if !self.target_filter(
                        self.rules.filters.get(filter.0 as usize),
                        bound_event,
                        session.caster,
                        candidate.entity,
                        None,
                        remaining,
                    )? {
                        return Ok(());
                    }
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
        let Some(position) = self.position_slot(candidate.entity) else {
            return AutoSelection::Missing;
        };
        let cell = position.cell_floor();
        match input {
            CastInput::Entity => {
                self.registry
                    .id(candidate.entity)
                    .map_or(AutoSelection::Missing, |id| {
                        AutoSelection::Selected(Selection {
                            public: AbilityTarget::Entity(id),
                            entity: Some(candidate.entity),
                            cell,
                            prepared: false,
                        })
                    })
            }
            CastInput::Cell => AutoSelection::Selected(Selection {
                public: AbilityTarget::Cell(cell),
                entity: None,
                cell,
                prepared: false,
            }),
        }
    }
}
