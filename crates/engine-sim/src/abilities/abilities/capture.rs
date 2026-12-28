// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derived reverse links for bounded captured memberships.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Watcher {
    pub(super) member: SlotHandle,
    pub(super) operation: OperationHandle,
    capture_index: usize,
}

impl Sim {
    /// Remove each reverse link in O(1), repairing the swapped link's owner.
    pub(super) fn remove_cast_watchers(
        &mut self,
        operation: OperationHandle,
        captured: &[(SlotHandle, i32, i32)],
        indices: &[usize],
    ) {
        debug_assert_eq!(captured.len(), indices.len());
        for (capture_index, (&(member, _, _), &index)) in captured.iter().zip(indices).enumerate() {
            let watchers = &mut self.abilities.watchers[member.slot as usize];
            let expected = watchers[index];
            assert!(
                expected.member == member
                    && expected.operation == operation
                    && expected.capture_index == capture_index,
                "reverse link identity"
            );
            let removed = watchers.swap_remove(index);
            debug_assert_eq!(removed.member, member);
            debug_assert_eq!(removed.capture_index, capture_index);
            if let Some(moved) = watchers.get(index).copied() {
                let session = self
                    .operation_store
                    .casts
                    .get_mut(moved.operation)
                    .expect("reverse link owner");
                session.watcher_indices[moved.capture_index] = index;
            }
        }
        self.abilities.capture_count -= captured.len();
    }
}

impl Sim {
    /// The first input binds a non-weapon request's acquisition target. Later
    /// stages are independent authored selections and keep their own filters.
    pub(super) fn first_acquisition_input(
        &self,
        session: &Session,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let record = self.operation_store.record(session.operation);
        let ability = &self.rules.abilities[record.ability.0 as usize];
        if record.trigger.weapon().is_some()
            || (ability.search_area.is_none() && ability.select_conditions.is_empty())
        {
            return Ok(false);
        }
        crate::spatial::spend(budget)?;
        Ok(self.weapons.first_input_step(record.ability) == Some(session.stage as usize))
    }

    pub(super) fn acquisition_conditions(
        &self,
        caster: CastActor,
        id: AbilityId,
        event: Event,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let ability = &self.rules.abilities[id.0 as usize];
        if ability.search_area.is_some() {
            self.ability_selected_target_valid(
                caster.entity().expect("validated acquisition"),
                id,
                event.target,
                event.target_cell,
                event.target_surface,
                budget,
            )
        } else {
            // A hidden subject's uniform may satisfy a static filter, but its
            // counters, tags and contents must not be probed via SelectCondition.
            if !ability.select_conditions.is_empty()
                && let Some(target) = event.target
                && self.entities.appearances.get(target.slot).is_some()
            {
                let Some(owner) = caster.owner(self) else {
                    return Ok(false);
                };
                let access = self.access_for_slot(owner, target, budget)?;
                if !access.visible {
                    return Ok(false);
                }
                if !access.identified {
                    match conditions::visit_bounded(
                        &self.rules,
                        &ability.select_conditions,
                        budget,
                        |op| validation::admission_condition_available(&self.rules, op),
                    ) {
                        Ok(()) => {}
                        Err(true) => return Err(()),
                        Err(false) => return Ok(false),
                    }
                }
            }
            for &condition in &ability.select_conditions {
                if !self.target_condition(event, condition, budget)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
    }

    /// Resolve a selected point exactly, or follow a still-authorized entity
    /// by its original identity. Never reconstruct an explicit surface as XY.
    pub(super) fn sample_cast_origin(
        &mut self,
        house: HouseId,
        target: AbilityTarget,
    ) -> Result<SpatialPose, AbilityDiagnosticKind> {
        match target {
            AbilityTarget::Cell(cell) => self.ground_pose_at_cell(cell),
            AbilityTarget::Surface(target) => self.authorized_surface(house, target),
            AbilityTarget::Entity(id) => {
                let entity = self
                    .registry
                    .get(id)
                    .ok_or(AbilityDiagnosticKind::InvalidTarget)?;
                let mut budget = self.area_work_remaining;
                let visible = self.visible_to_slot(house, entity, &mut budget);
                self.area_work_remaining = budget;
                if !visible.map_err(|()| AbilityDiagnosticKind::CaptureBudget)? {
                    return Err(AbilityDiagnosticKind::InvalidTarget);
                }
                self.spatial_pose_slot(entity)
            }
        }
        .ok_or(AbilityDiagnosticKind::InvalidTarget)
    }

    pub(super) fn selection_matches_filters(
        &self,
        caster: CastActor,
        entity: SlotHandle,
        event: Event,
        filters: [Option<engine_schema::FilterId>; 2],
        require_visible_status: Option<engine_schema::StatusId>,
        work: &mut usize,
    ) -> Result<bool, ()> {
        if let Some(status) = require_visible_status {
            let Some(observer) = caster.owner(self) else {
                return Ok(false);
            };
            if !self.status_disclosed(observer, entity, status, work)? {
                return Ok(false);
            }
        }
        if self.entities.appearances.get(entity.slot).is_some() {
            let Some(observer) = caster.owner(self) else {
                return Ok(false);
            };
            let access = self.access_for_slot(observer, entity, work)?;
            if !access.visible {
                return Ok(false);
            }
            if !access.identified {
                let Some(face) = access.appearance else {
                    return Ok(false);
                };
                for id in filters.into_iter().flatten() {
                    if !self.apparent_filter_matches(
                        observer,
                        face,
                        &self.rules.filters[id.0 as usize],
                        work,
                    )? {
                        return Ok(false);
                    }
                }
                return Ok(true);
            }
        }
        for filter in filters.into_iter().flatten() {
            if !self.target_filter(
                self.rules.filters.get(filter.0 as usize),
                event,
                caster,
                entity,
                None,
                work,
            )? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(super) fn capture_for_step(
        &mut self,
        session: &Session,
        selection: Selection,
        step: StepInfo,
    ) -> Result<Option<CapturedGroup>, AbilityDiagnosticKind> {
        let event = Event {
            bucket: None,
            subject: session.caster.target(),
            source: session.caster.entity(),
            caster_house: Some(
                self.operation_store
                    .record(session.operation)
                    .initiator_house,
            ),
            target: selection.entity,
            target_cell: Some(selection.cell),
            target_surface: match selection.public {
                AbilityTarget::Surface(target) => Some(target),
                _ => None,
            },
            depth: 0,
            sequence_parent: None,
        };
        let mut acquisition_budget = self.area_work_remaining;
        let acquisition = self
            .first_acquisition_input(session, &mut acquisition_budget)
            .and_then(|first| {
                if first {
                    self.acquisition_conditions(
                        session.caster,
                        self.operation_store.record(session.operation).ability,
                        event,
                        &mut acquisition_budget,
                    )
                } else {
                    Ok(true)
                }
            });
        self.area_work_remaining = acquisition_budget;
        match acquisition {
            Ok(true) => {}
            Ok(false) => return Err(AbilityDiagnosticKind::InvalidTarget),
            Err(()) => return Err(AbilityDiagnosticKind::CaptureBudget),
        }
        if let Some(entity) = selection.entity {
            let house = self
                .operation_store
                .record(session.operation)
                .initiator_house;
            let mut budget = self.area_work_remaining;
            let visible = self.visible_to_slot(house, entity, &mut budget);
            self.area_work_remaining = budget;
            if !self.is_alive_slot(entity)
                || !visible.map_err(|()| AbilityDiagnosticKind::CaptureBudget)?
            {
                return Err(AbilityDiagnosticKind::InvalidTarget);
            }
            let mut budget = self.area_work_remaining;
            let filters = [
                self.rules.abilities
                    [self.operation_store.record(session.operation).ability.0 as usize]
                    .target_filter,
                step.target_filter,
            ];
            let matched = self.selection_matches_filters(
                session.caster,
                entity,
                event,
                filters,
                step.require_visible_status,
                &mut budget,
            );
            self.area_work_remaining = budget;
            if !matched.map_err(|()| AbilityDiagnosticKind::CaptureBudget)? {
                return Err(AbilityDiagnosticKind::InvalidTarget);
            }
        } else if step.target_filter.is_some() {
            return Err(AbilityDiagnosticKind::Unsupported);
        }
        let Some(area_id) = step.capture.area() else {
            return Ok(None);
        };
        let Some(&area) = self.rules.search_areas.get(area_id.0 as usize) else {
            return Err(AbilityDiagnosticKind::Unsupported);
        };
        let house = self
            .operation_store
            .record(session.operation)
            .initiator_house;
        let origin = if matches!(step.capture, engine_schema::CapturePlan::Previous(_)) {
            session
                .previous_target
                .ok_or(AbilityDiagnosticKind::InvalidTarget)?
        } else {
            selection.public
        };
        let pose = self.sample_cast_origin(house, origin)?;
        let center = pose.position.cell_floor();
        let mut budget = self.area_work_remaining;
        let caster = session.caster;
        let result = if self.fog.is_none() {
            self.search_area_targets_at(caster, pose, event, area, &mut budget)
        } else {
            self.search_area_targets_at_filtered(
                caster,
                pose,
                event,
                area,
                &mut budget,
                |candidate, remaining| self.visible_to_slot(house, candidate, remaining),
            )
        };
        self.area_work_remaining = budget;
        let mut captured = Vec::new();
        for member in result.map_err(|()| AbilityDiagnosticKind::CaptureBudget)? {
            let pos = self
                .position_slot(member)
                .ok_or(AbilityDiagnosticKind::InvalidTarget)?
                .cell_floor();
            let dx = pos
                .x
                .checked_sub(center.x)
                .ok_or(AbilityDiagnosticKind::InvalidTarget)?;
            let dy = pos
                .y
                .checked_sub(center.y)
                .ok_or(AbilityDiagnosticKind::InvalidTarget)?;
            captured.push((member, dx, dy));
        }
        if captured.is_empty() && !step.allow_empty {
            return Err(AbilityDiagnosticKind::InvalidTarget);
        }
        captured.sort_unstable_by_key(|item| item.0);
        Ok(Some(captured))
    }
    /// Capacity is checked before changing either the group or reverse links.
    pub(super) fn set_cast_capture(
        &mut self,
        operation: OperationHandle,
        captured: Vec<(SlotHandle, i32, i32)>,
    ) -> Result<(), AbilityDiagnosticKind> {
        let session = self
            .operation_store
            .casts
            .get(operation)
            .expect("live cast");
        let old_len = session.captured.len();
        if self.abilities.capture_count - old_len + captured.len() > MAX_CAPTURED_MEMBERSHIPS {
            return Err(AbilityDiagnosticKind::CaptureBudget);
        }
        debug_assert!(captured.windows(2).all(|pair| pair[0].0 < pair[1].0));
        let session = self
            .operation_store
            .casts
            .get_mut(operation)
            .expect("live cast");
        let old = std::mem::take(&mut session.captured);
        let old_indices = std::mem::take(&mut session.watcher_indices);
        self.remove_cast_watchers(operation, &old, &old_indices);
        let mut indices = Vec::with_capacity(captured.len());
        for (capture_index, &(member, _, _)) in captured.iter().enumerate() {
            let slot = member.slot as usize;
            if self.abilities.watchers.len() <= slot {
                self.abilities.watchers.resize_with(slot + 1, Vec::new);
            }
            let watchers = &mut self.abilities.watchers[slot];
            indices.push(watchers.len());
            watchers.push(Watcher {
                member,
                operation,
                capture_index,
            });
        }
        self.abilities.capture_count += captured.len();
        let session = self
            .operation_store
            .casts
            .get_mut(operation)
            .expect("live cast");
        session.captured = captured;
        session.watcher_indices = indices;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
