// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse, bounded contact roots for contested ground cells.
use super::*;
use engine_map::{SurfaceId, SurfaceNode};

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
    node: SurfaceNode,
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

    fn has(&self, mover: SlotHandle, node: SurfaceNode, target: SlotHandle) -> bool {
        self.0.get(mover.slot).is_some_and(|entry| {
            entry.mover == mover && entry.node == node && entry.targets.iter().any(|&v| v == target)
        })
    }

    fn record(
        &mut self,
        mover: SlotHandle,
        node: SurfaceNode,
        target: SlotHandle,
        current: ContactTargets,
    ) {
        let mut targets = self
            .0
            .get(mover.slot)
            .filter(|entry| entry.mover == mover && entry.node == node)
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
                node,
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
        h.i64(i64::from(entry.node.cell.x));
        h.i64(i64::from(entry.node.cell.y));
        h.u32(u32::from(entry.node.surface.0));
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
        self.has_attempted_contact_node(
            mover,
            SurfaceNode {
                surface: SurfaceId(0),
                cell,
            },
            target,
        )
    }

    pub(super) fn has_attempted_contact_node(
        &self,
        mover: SlotHandle,
        node: SurfaceNode,
        target: SlotHandle,
    ) -> bool {
        self.movement.contact_track.has(mover, node, target)
    }

    fn contact_attachment_fits(
        &self,
        mover: SlotHandle,
        node: SurfaceNode,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let children = self.attachment_children(mover);
        if children.is_empty() {
            return Ok(true);
        }
        *budget = budget
            .checked_sub(children.len().saturating_add(1))
            .ok_or(())?;
        let Some(terrain) = self.map.as_ref().and_then(|map| map.surface_cell(node)) else {
            return Ok(false);
        };
        let pose = SpatialPose {
            position: straight::center(node.cell),
            z: engine_math::terrain_level_z(terrain.height),
            layer: Layer::Ground,
            surface_id: node.surface.0,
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
        self.contact_candidates_node(
            mover,
            SurfaceNode {
                surface: SurfaceId(0),
                cell,
            },
            budget,
        )
    }

    pub(super) fn contact_candidates_node(
        &self,
        mover: SlotHandle,
        node: SurfaceNode,
        budget: &mut usize,
    ) -> Result<Option<ContactTargets>, ()> {
        self.contact_candidates_inner(mover, node, budget, true)
    }

    pub(super) fn contact_candidates_fresh(
        &self,
        mover: SlotHandle,
        cell: CellCoord,
        budget: &mut usize,
    ) -> Result<Option<ContactTargets>, ()> {
        self.contact_candidates_fresh_node(
            mover,
            SurfaceNode {
                surface: SurfaceId(0),
                cell,
            },
            budget,
        )
    }

    pub(super) fn contact_candidates_fresh_node(
        &self,
        mover: SlotHandle,
        node: SurfaceNode,
        budget: &mut usize,
    ) -> Result<Option<ContactTargets>, ()> {
        self.contact_candidates_inner(mover, node, budget, false)
    }

    fn contact_target_eligible(
        &self,
        mover: SlotHandle,
        target: SlotHandle,
        node: SurfaceNode,
        budget: &mut usize,
        honor_previous: bool,
    ) -> Result<bool, ()> {
        if target != mover
            && self.is_alive_slot(target)
            && !self.rules.pathfinding.passage_rules.is_empty()
        {
            let decision = self
                .resolve_path_passage_slot(mover, target, budget)
                .map_err(|_| ())?;
            match decision {
                Some(engine_schema::PassageDecision::Block) => return Ok(false),
                Some(engine_schema::PassageDecision::Prospective(_)) => {
                    return Ok(self.event_rules.listens(
                        Bucket::Contact,
                        self.entities.templates[mover.slot as usize],
                    ));
                }
                _ => {}
            }
        }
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
        if honor_previous && self.has_attempted_contact_node(mover, node, target) {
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
            self.contact_event(mover, target, node.cell),
            mover,
            target,
            Some(engine_schema::Relation::Enemy),
            budget,
        )
    }

    fn contact_candidates_inner(
        &self,
        mover: SlotHandle,
        node: SurfaceNode,
        budget: &mut usize,
        honor_previous: bool,
    ) -> Result<Option<ContactTargets>, ()> {
        if !self.is_alive_slot(mover) {
            return Ok(None);
        }
        let targets = ContactTargets(self.actual_ground_occupants_node(node));
        if targets.iter().next().is_none() {
            return Ok(None);
        }
        for &target in targets.iter() {
            if !self.contact_target_eligible(mover, target, node, budget, honor_previous)? {
                return Ok(None);
            }
        }
        Ok(self
            .contact_attachment_fits(mover, node, budget)?
            .then_some(targets))
    }

    fn contact_step_valid(
        &self,
        mover: SlotHandle,
        placement: CellLease,
        node: SurfaceNode,
        via_link: bool,
    ) -> bool {
        let from = placement.cell;
        let cell = node.cell;
        let Some(map) = self.map.as_ref() else {
            return false;
        };
        let Some(profile) = self
            .effective_ground_locomotor(mover)
            .ok()
            .flatten()
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
        else {
            return false;
        };
        let from_node = placement.node();
        let step = self
            .movement
            .units
            .get(mover.slot)
            .and_then(|unit| unit.path.front_step());
        if via_link {
            step.is_some_and(|step| step.via_link && step.node == node)
                && self.surface_link_valid(
                    mover,
                    placement,
                    CellLease {
                        surface: node.surface,
                        cell,
                        slot: SubSlot::Whole,
                    },
                )
        } else if from_node.surface.0 == 0 && node.surface.0 == 0 {
            crate::search::clearance_ok(map, from, profile.nav_clearance)
                && map
                    .cell(from)
                    .is_some_and(|terrain| terrain_allows(Some(profile), terrain))
                && straight::open_cross_configured(
                    map,
                    from,
                    cell,
                    profile.surfaces.0,
                    &profile.speed_by_land,
                    (profile.nav_clearance, self.rules.pathfinding.corner_mode),
                    |point| point != cell && self.movement.occupancy.any(point),
                )
        } else {
            let search_profile = crate::search::SearchProfile {
                surfaces: profile.surfaces.0,
                speed_by_land: &profile.speed_by_land,
                nav_clearance: profile.nav_clearance,
                corner_mode: self.rules.pathfinding.corner_mode,
            };
            crate::search::can_cross_surface(map, from_node, node, &search_profile, &|node| {
                self.surface_enabled(node)
            }) && (search_profile.corner_mode != engine_schema::CornerMode::Strict
                || from.x == cell.x
                || from.y == cell.y
                || [
                    CellCoord {
                        x: from.x,
                        y: cell.y,
                    },
                    CellCoord {
                        x: cell.x,
                        y: from.y,
                    },
                ]
                .into_iter()
                .all(|cell| {
                    self.movement
                        .occupants_node(SurfaceNode {
                            cell,
                            surface: from_node.surface,
                        })
                        .iter()
                        .all(Option::is_none)
                }))
        }
    }

    #[cfg(test)]
    pub(super) fn dispatch_contact<const TRACE: bool>(
        &mut self,
        mover: SlotHandle,
        targets: ContactTargets,
        cell: CellCoord,
        budget: &mut usize,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        self.dispatch_contact_node::<TRACE>(
            mover,
            targets,
            (
                SurfaceNode {
                    surface: SurfaceId(0),
                    cell,
                },
                false,
            ),
            budget,
            frame_derived,
            fused,
        );
    }

    pub(super) fn dispatch_contact_node<const TRACE: bool>(
        &mut self,
        mover: SlotHandle,
        targets: ContactTargets,
        (node, via_link): (SurfaceNode, bool),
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
        let cell = node.cell;
        let Some(pose) = self
            .spatial_pose_slot(mover)
            .filter(|pose| pose.layer == Layer::Ground)
        else {
            return;
        };
        let original_cell = pose.position.cell_floor();
        let original_surface = pose.surface_id;
        if !self.contact_step_valid(mover, placement, node, via_link) {
            return;
        }
        let before = *budget;
        match self.contact_candidates_node(mover, node, budget) {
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
                || (changed && !self.contact_step_valid(mover, placement, node, via_link))
                || self
                    .effective_ground_locomotor(mover)
                    .ok()
                    .flatten()
                    .is_none()
            {
                break;
            }
            let current = ContactTargets(self.actual_ground_occupants_node(node));
            if !current.iter().any(|&v| v == target)
                || self.has_attempted_contact_node(mover, node, target)
            {
                continue;
            }
            if changed {
                match self.contact_target_eligible(mover, target, node, budget, false) {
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
                .record(mover, node, target, current);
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

#[cfg(test)]
#[path = "contact_surface_tests.rs"]
mod surface_tests;
