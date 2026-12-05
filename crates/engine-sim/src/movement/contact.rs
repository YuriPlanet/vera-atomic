// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse, bounded contact roots for contested ground cells.
use super::*;

pub(super) const CONTACT_WORK_PER_FRAME: usize = 65_536;

impl Sim {
    fn contact_attachment_fits(
        &self,
        mover: SlotHandle,
        cell: CellCoord,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let children = self.attachment_children(mover);
        if children.is_empty() {
            return Ok(true);
        }
        *budget = budget
            .checked_sub(children.len().saturating_add(1))
            .ok_or(())?;
        let Some(z) = self.terrain_z(straight::center(cell)) else {
            return Ok(false);
        };
        let pose = SpatialPose {
            position: straight::center(cell),
            z,
            layer: Layer::Ground,
            surface_id: 0,
        };
        Ok(topology::attachment_positions_representable(
            &self.rules,
            &self.entities,
            mover,
            pose,
            self.movement.facing(mover),
        ))
    }

    fn contact_event(&self, mover: SlotHandle, target: SlotHandle, cell: CellCoord) -> Event {
        Event {
            bucket: Some(Bucket::Contact),
            subject: SlotTarget::Entity(mover),
            source: Some(mover),
            caster_house: self.owner_slot(mover),
            target: Some(target),
            target_cell: Some(cell),
            depth: 0,
            sequence_parent: None,
        }
    }

    pub(super) fn contact_candidate(
        &self,
        mover: SlotHandle,
        cell: CellCoord,
        budget: &mut usize,
    ) -> Result<Option<SlotHandle>, ()> {
        self.contact_candidate_inner(mover, cell, budget, true)
    }

    pub(super) fn contact_candidate_fresh(
        &self,
        mover: SlotHandle,
        cell: CellCoord,
        budget: &mut usize,
    ) -> Result<Option<SlotHandle>, ()> {
        self.contact_candidate_inner(mover, cell, budget, false)
    }

    fn contact_candidate_inner(
        &self,
        mover: SlotHandle,
        cell: CellCoord,
        budget: &mut usize,
        honor_previous: bool,
    ) -> Result<Option<SlotHandle>, ()> {
        let Some(id) = self.effective_ground_locomotor(mover).ok().flatten() else {
            return Ok(None);
        };
        let locomotor = &self.rules.locomotors[id.0 as usize];
        if locomotor.crush_tags.is_empty() {
            return Ok(None);
        }
        let Some(target) = self.actual_ground_occupant(cell) else {
            return Ok(None);
        };
        if target == mover
            || self.house_setup[self.entities.owners[mover.slot as usize].0 as usize].alliance
                == self.house_setup[self.entities.owners[target.slot as usize].0 as usize].alliance
        {
            return Ok(None);
        }
        let template = self.entities.templates[mover.slot as usize];
        if !self.event_rules.listens(Bucket::Contact, template) {
            return Ok(None);
        }
        if honor_previous
            && self
                .movement
                .units
                .get(mover.slot)
                .is_some_and(|unit| unit.last_contact == Some((target, cell)))
        {
            return Ok(self
                .contact_attachment_fits(mover, cell, budget)?
                .then_some(target));
        }
        let mut matched = false;
        for &tag in &locomotor.crush_tags {
            *budget = budget.checked_sub(1).ok_or(())?;
            if self.has_tag_slot(SlotTarget::Entity(target), tag) {
                matched = true;
                break;
            }
        }
        if !matched {
            return Ok(None);
        }
        let filter = locomotor
            .crush_filter
            .and_then(|id| self.rules.filters.get(id.0 as usize));
        let event = self.contact_event(mover, target, cell);
        if self.target_filter(
            filter,
            event,
            mover,
            target,
            Some(engine_schema::Relation::Enemy),
            budget,
        )? && self.contact_attachment_fits(mover, cell, budget)?
        {
            Ok(Some(target))
        } else {
            Ok(None)
        }
    }

    pub(super) fn dispatch_contact<const TRACE: bool>(
        &mut self,
        mover: SlotHandle,
        target: SlotHandle,
        cell: CellCoord,
        budget: &mut usize,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        if *fused || !self.is_alive_slot(mover) || self.actual_ground_occupant(cell) != Some(target)
        {
            return;
        }
        let Some(unit) = self.movement.units.get(mover.slot) else {
            return;
        };
        if unit.last_contact == Some((target, cell)) {
            return;
        }
        let Some(from) = self
            .movement
            .anchors
            .get(mover.slot as usize)
            .and_then(Option::as_ref)
            .and_then(|anchor| anchor.cell)
        else {
            return;
        };
        let Some(map) = self.map.as_ref() else {
            return;
        };
        let Some(profile) = self
            .effective_ground_locomotor(mover)
            .ok()
            .flatten()
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
        else {
            return;
        };
        if !map.can_cross_surfaces(from, cell, profile.surfaces.0)
            || [from, cell].into_iter().any(|point| {
                map.cell(point)
                    .is_none_or(|terrain| !terrain_allows(Some(profile), terrain))
            })
        {
            return;
        }
        if from.x != cell.x && from.y != cell.y {
            for side in [
                CellCoord {
                    x: from.x,
                    y: cell.y,
                },
                CellCoord {
                    x: cell.x,
                    y: from.y,
                },
            ] {
                if self.movement.occupancy.owner(side).is_some()
                    || map
                        .cell(side)
                        .is_none_or(|terrain| !terrain_allows(Some(profile), terrain))
                {
                    return;
                }
            }
        }
        let before = *budget;
        match self.contact_candidate(mover, cell, budget) {
            Ok(Some(current)) if current == target => {}
            Ok(_) => return,
            Err(()) => {
                if !self
                    .movement
                    .diagnostics
                    .iter()
                    .any(|d| d.kind == MovementDiagnosticKind::ContactBudget)
                {
                    self.movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: None,
                        kind: MovementDiagnosticKind::ContactBudget,
                    });
                }
                if before == CONTACT_WORK_PER_FRAME {
                    self.commit_motion(MotionDelta {
                        entity: mover,
                        action: MotionAction::Blocked(None),
                    });
                }
                return;
            }
        }
        if self
            .movement
            .contact_seen
            .get(target.slot as usize)
            .copied()
            .flatten()
            == Some((self.frame, target.generation))
        {
            self.movement
                .units
                .get_mut(mover.slot)
                .expect("checked contact mover")
                .last_contact = Some((target, cell));
            return;
        }
        self.movement
            .units
            .get_mut(mover.slot)
            .expect("checked contact mover")
            .last_contact = Some((target, cell));
        let slot = target.slot as usize;
        if self.movement.contact_seen.len() <= slot {
            self.movement.contact_seen.resize(slot + 1, None);
        }
        self.movement.contact_seen[slot] = Some((self.frame, target.generation));
        let event = self.contact_event(mover, target, cell);
        self.drain::<TRACE>(event, &[], frame_derived, fused);
    }
}

#[cfg(test)]
#[path = "contact_tests.rs"]
mod tests;
