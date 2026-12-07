// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse, bounded contact roots for contested ground cells.
use super::*;

pub(super) const CONTACT_WORK_PER_FRAME: usize = 65_536;

/// The complete, slot-ordered set of actual occupants qualified for contact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ContactTargets([Option<SlotHandle>; 5]);

impl ContactTargets {
    pub(super) fn iter(&self) -> impl Iterator<Item = &SlotHandle> {
        self.0.iter().flatten()
    }
}

#[derive(Clone)]
struct Attempt {
    mover: SlotHandle,
    cell: CellCoord,
    targets: ContactTargets,
}

/// Only movers which attempted a contact retain state. Handles include generations.
#[derive(Default)]
pub(super) struct ContactTrack(DenseSparseSet<Attempt>);

impl ContactTrack {
    pub(super) fn forget(&mut self, mover: SlotHandle) {
        if self
            .0
            .get(mover.slot)
            .is_some_and(|entry| entry.mover == mover)
        {
            self.0.remove(mover.slot);
        }
    }

    fn has(&self, mover: SlotHandle, cell: CellCoord, target: SlotHandle) -> bool {
        self.0.get(mover.slot).is_some_and(|entry| {
            entry.mover == mover && entry.cell == cell && entry.targets.iter().any(|&v| v == target)
        })
    }

    fn record(
        &mut self,
        mover: SlotHandle,
        cell: CellCoord,
        target: SlotHandle,
        current: ContactTargets,
    ) {
        let mut targets = self
            .0
            .get(mover.slot)
            .filter(|entry| entry.mover == mover && entry.cell == cell)
            .map_or(ContactTargets([None; 5]), |entry| entry.targets);
        for value in &mut targets.0 {
            if value.is_some_and(|v| !current.iter().any(|&live| live == v)) {
                *value = None;
            }
        }
        if !targets.iter().any(|&v| v == target) {
            *targets
                .0
                .iter_mut()
                .find(|v| v.is_none())
                .expect("at most five occupants") = Some(target);
        }
        targets.0.sort_unstable();
        let empty = targets.0.iter().take_while(|v| v.is_none()).count();
        targets.0.rotate_left(empty);
        self.0.insert(
            mover.slot,
            Attempt {
                mover,
                cell,
                targets,
            },
        );
    }

    pub(super) fn hash_slot(&self, slot: u32, h: &mut crate::hash::Fnv) {
        let Some(entry) = self.0.get(slot) else {
            h.u8(0);
            return;
        };
        h.u8(1);
        h.u32(entry.mover.slot);
        h.u32(entry.mover.generation);
        h.i64(i64::from(entry.cell.x));
        h.i64(i64::from(entry.cell.y));
        h.u64(entry.targets.iter().count() as u64);
        for target in entry.targets.iter() {
            h.u32(target.slot);
            h.u32(target.generation);
        }
    }
}

impl Movement {
    pub(super) fn forget_contact(&mut self, mover: SlotHandle) {
        self.contact_track.forget(mover);
    }
}

impl Sim {
    pub(super) fn has_attempted_contact(
        &self,
        mover: SlotHandle,
        cell: CellCoord,
        target: SlotHandle,
    ) -> bool {
        self.movement.contact_track.has(mover, cell, target)
    }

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

    pub(super) fn contact_candidates(
        &self,
        mover: SlotHandle,
        cell: CellCoord,
        budget: &mut usize,
    ) -> Result<Option<ContactTargets>, ()> {
        self.contact_candidates_inner(mover, cell, budget, true)
    }

    pub(super) fn contact_candidates_fresh(
        &self,
        mover: SlotHandle,
        cell: CellCoord,
        budget: &mut usize,
    ) -> Result<Option<ContactTargets>, ()> {
        self.contact_candidates_inner(mover, cell, budget, false)
    }

    fn contact_target_eligible(
        &self,
        mover: SlotHandle,
        target: SlotHandle,
        cell: CellCoord,
        budget: &mut usize,
        honor_previous: bool,
    ) -> Result<bool, ()> {
        let Some(id) = self.effective_ground_locomotor(mover).ok().flatten() else {
            return Ok(false);
        };
        let locomotor = &self.rules.locomotors[id.0 as usize];
        if locomotor.crush_tags.is_empty()
            || target == mover
            || !self.is_alive_slot(target)
            || self.house_setup[self.entities.owners[mover.slot as usize].0 as usize].alliance
                == self.house_setup[self.entities.owners[target.slot as usize].0 as usize].alliance
            || !self.event_rules.listens(
                Bucket::Contact,
                self.entities.templates[mover.slot as usize],
            )
        {
            return Ok(false);
        }
        if honor_previous && self.has_attempted_contact(mover, cell, target) {
            return Ok(true);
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
            return Ok(false);
        }
        let filter = locomotor
            .crush_filter
            .and_then(|id| self.rules.filters.get(id.0 as usize));
        self.target_filter(
            filter,
            self.contact_event(mover, target, cell),
            mover,
            target,
            Some(engine_schema::Relation::Enemy),
            budget,
        )
    }

    fn contact_candidates_inner(
        &self,
        mover: SlotHandle,
        cell: CellCoord,
        budget: &mut usize,
        honor_previous: bool,
    ) -> Result<Option<ContactTargets>, ()> {
        if !self.is_alive_slot(mover) {
            return Ok(None);
        }
        let targets = ContactTargets(self.actual_ground_occupants(cell));
        if targets.iter().next().is_none() {
            return Ok(None);
        }
        for &target in targets.iter() {
            if !self.contact_target_eligible(mover, target, cell, budget, honor_previous)? {
                return Ok(None);
            }
        }
        Ok(self
            .contact_attachment_fits(mover, cell, budget)?
            .then_some(targets))
    }

    pub(super) fn dispatch_contact<const TRACE: bool>(
        &mut self,
        mover: SlotHandle,
        targets: ContactTargets,
        cell: CellCoord,
        budget: &mut usize,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        if *fused || !self.is_alive_slot(mover) {
            return;
        }
        let Some(anchor) = self
            .movement
            .anchors
            .get(mover.slot as usize)
            .and_then(Option::as_ref)
        else {
            return;
        };
        let Some(placement) = anchor.placement else {
            return;
        };
        let nonexclusive = anchor.nonexclusive;
        let from = placement.cell;
        let Some(pose) = self
            .spatial_pose_slot(mover)
            .filter(|pose| pose.layer == Layer::Ground)
        else {
            return;
        };
        let original_cell = pose.position.cell_floor();
        let original_surface = pose.surface_id;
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
                !crate::search::clearance_ok(map, point, profile.nav_clearance)
                    || map
                        .cell(point)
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
                if !crate::search::clearance_ok(map, side, profile.nav_clearance)
                    || self.movement.occupancy.any(side)
                    || map
                        .cell(side)
                        .is_none_or(|terrain| !terrain_allows(Some(profile), terrain))
                {
                    return;
                }
            }
        }
        let before = *budget;
        match self.contact_candidates(mover, cell, budget) {
            Ok(Some(current)) if current == targets => {}
            Ok(_) => return,
            Err(()) => {
                self.contact_budget_exhausted(mover, before);
                return;
            }
        }
        // The first root uses the complete preflight. Once a root has run,
        // subsequent roots recheck eligibility using the remaining allowance.
        let mut changed = false;
        for &target in targets.iter() {
            if *fused
                || !self.is_alive_slot(mover)
                || self
                    .movement
                    .anchors
                    .get(mover.slot as usize)
                    .and_then(Option::as_ref)
                    .is_none_or(|anchor| {
                        anchor.placement != Some(placement) || anchor.nonexclusive != nonexclusive
                    })
                || self.spatial_pose_slot(mover).is_none_or(|pose| {
                    pose.layer != Layer::Ground
                        || pose.position.cell_floor() != original_cell
                        || pose.surface_id != original_surface
                })
                || self
                    .effective_ground_locomotor(mover)
                    .ok()
                    .flatten()
                    .is_none()
            {
                break;
            }
            let current = ContactTargets(self.actual_ground_occupants(cell));
            if !current.iter().any(|&v| v == target)
                || self.has_attempted_contact(mover, cell, target)
            {
                continue;
            }
            if changed {
                match self.contact_target_eligible(mover, target, cell, budget, false) {
                    Ok(true) => {}
                    Ok(false) => continue,
                    Err(()) => {
                        self.contact_budget_exhausted(mover, before);
                        break;
                    }
                }
            }
            self.movement
                .contact_track
                .record(mover, cell, target, current);
            let slot = target.slot as usize;
            if self.movement.contact_seen.get(slot).copied().flatten()
                == Some((self.frame, target.generation))
            {
                continue;
            }
            if self.movement.contact_seen.len() <= slot {
                self.movement.contact_seen.resize(slot + 1, None);
            }
            self.movement.contact_seen[slot] = Some((self.frame, target.generation));
            self.drain::<TRACE>(
                self.contact_event(mover, target, cell),
                &[],
                frame_derived,
                fused,
            );
            changed = true;
        }
    }

    fn contact_budget_exhausted(&mut self, mover: SlotHandle, before: usize) {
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
    }
}

#[cfg(test)]
#[path = "contact_tests.rs"]
mod tests;
